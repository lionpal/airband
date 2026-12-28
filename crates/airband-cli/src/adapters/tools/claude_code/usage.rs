//! Reading Claude Code rate limits through Claude Code itself — never by calling Anthropic's OAuth API
//! directly.
//!
//! Three official paths, fastest first:
//! 1. Passive `rate_limit_event` frames streamed by held Claude sessions (`record_passive_line`), zero cost.
//! 2. Claude Code's `stream-json` `get_usage` control request (~375 ms, zero tokens spent).
//! 3. A minimal 1-turn Haiku check (`claude -p --model haiku ...`), used after a window's reset time has passed
//!    so Claude itself refreshes the token and resets the expired window back to 0% (or when an older `claude`
//!    binary does not answer `get_usage`).
use airband_core::radio::Limit;
use serde_json::Value;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const CONTROL_TIMEOUT: Duration = Duration::from_secs(15);
const TURN_TIMEOUT: Duration = Duration::from_secs(30);

/// Normalize a timestamp from seconds or milliseconds into milliseconds since 1970.
fn to_ms(v: &Value) -> Option<u64> {
    if let Some(n) = v.as_u64() {
        return (n > 0).then(|| if n < 10_000_000_000 { n.saturating_mul(1000) } else { n });
    }
    if let Some(n) = v.as_f64().filter(|n| n.is_finite() && *n > 0.0) {
        let n = n as u64;
        return Some(if n < 10_000_000_000 { n.saturating_mul(1000) } else { n });
    }
    v.as_str().and_then(airband_core::clock::parse_rfc3339).filter(|&ms| ms > 0)
}

fn window_name(key: &str) -> Option<&'static str> {
    match key {
        "seven_day" => Some("week"),
        "five_hour" => Some("5 hours"),
        _ => None,
    }
}

fn fraction(raw: f64) -> f64 {
    let v = if raw > 1.0 { raw / 100.0 } else { raw };
    v.clamp(0.0, 1.0)
}

/// Parse a `rate_limit_event` JSON line emitted by `claude -p --output-format stream-json`.
/// Supports both `rate_limit_info.unifiedWindows.{seven_day, five_hour}` and top-level
/// `rate_limit_info.{rateLimitType, utilization, resetsAt, status}`.
pub(crate) fn parse_rate_limit_event(line: &str) -> Option<Vec<Limit>> {
    if !line.contains("rate_limit_event") {
        return None;
    }
    let v: Value = serde_json::from_str(line).ok()?;
    if v["type"].as_str() != Some("rate_limit_event") {
        return None;
    }
    let info = v.get("rate_limit_info")?;
    let mut windows = Vec::new();
    if let Some(unified) = info.get("unifiedWindows").and_then(Value::as_object) {
        for key in ["seven_day", "five_hour"] {
            let Some(w) = unified.get(key) else { continue };
            let Some(name) = window_name(key) else { continue };
            let used = w
                .get("utilization")
                .and_then(Value::as_f64)
                .map(fraction)
                .or_else(|| (w["status"].as_str() == Some("rejected")).then_some(1.0));
            if let Some(used) = used {
                let resets_at = w.get("resetsAt").or_else(|| w.get("resets_at")).and_then(to_ms);
                windows.push(Limit { name: name.into(), used, resets_at });
            }
        }
    }
    if windows.is_empty()
        && let Some(kind) = info["rateLimitType"].as_str().and_then(window_name)
    {
        let used = info
            .get("utilization")
            .and_then(Value::as_f64)
            .map(fraction)
            .or_else(|| (info["status"].as_str() == Some("rejected")).then_some(1.0));
        if let Some(used) = used {
            let resets_at = info.get("resetsAt").or_else(|| info.get("resets_at")).and_then(to_ms);
            windows.push(Limit { name: kind.into(), used, resets_at });
        }
    }
    (!windows.is_empty()).then_some(windows)
}

/// Parse the `control_response` line for `{"subtype":"get_usage"}`.
pub(crate) fn parse_control_usage(line: &str) -> Option<Result<Vec<Limit>, String>> {
    if !line.contains("control_response") {
        return None;
    }
    let v: Value = serde_json::from_str(line).ok()?;
    if v["type"].as_str() != Some("control_response") {
        return None;
    }
    let resp = v.get("response")?;
    if resp["request_id"].as_str() != Some("u1") {
        return None;
    }
    if resp["subtype"].as_str() != Some("success") {
        let msg = resp["error"].as_str().or_else(|| resp["message"].as_str()).unwrap_or("Claude Code could not read usage.");
        return Some(Err(msg.to_string()));
    }
    let inner = resp.get("response")?;
    if inner["rate_limits_available"].as_bool() == Some(false) {
        return Some(Err("No usage windows are available for this login.".into()));
    }
    let rates = inner.get("rate_limits")?;
    let mut windows = Vec::new();
    for key in ["seven_day", "five_hour"] {
        let Some(w) = rates.get(key) else { continue };
        let Some(raw) = w.get("utilization").and_then(Value::as_f64) else { continue };
        let Some(name) = window_name(key) else { continue };
        let resets_at = w.get("resets_at").or_else(|| w.get("resetsAt")).and_then(to_ms);
        windows.push(Limit { name: name.into(), used: (raw / 100.0).clamp(0.0, 1.0), resets_at });
    }
    if windows.is_empty() {
        Some(Err("No usage windows were reported.".into()))
    } else {
        Some(Ok(windows))
    }
}

/// Passively capture rate-limit events from a running held Claude session's stdout into `~/.airband/usage.json`.
pub(crate) fn record_passive_line(line: &str) {
    let Some(limits) = parse_rate_limit_event(line) else { return };
    let identity = crate::adapters::local_identity(super::HARNESS);
    let label = local_account_email().unwrap_or_default();
    let by = crate::adapters::logins::usage_cache::local_station();
    let _ = crate::adapters::logins::usage_cache::record_windows(super::HARNESS, &identity, &label, limits, &by);
}

/// Record a usage-limit hit observed in a Claude Code StopFailure hook / transcript.
#[cfg(not(test))]
pub(crate) fn record_limit_hit(resets_secs: Option<u64>) {
    let identity = crate::adapters::local_identity(super::HARNESS);
    let label = local_account_email().unwrap_or_default();
    let by = crate::adapters::logins::usage_cache::local_station();
    let limits = vec![Limit { name: "week".into(), used: 1.0, resets_at: resets_secs.map(|s| s.saturating_mul(1000)) }];
    let _ = crate::adapters::logins::usage_cache::record_windows(super::HARNESS, &identity, &label, limits, &by);
}

fn local_account_email() -> Option<String> {
    let moved = crate::adapters::moved_home(super::HARNESS);
    let file = moved.unwrap_or_else(crate::config::home).join(".claude.json");
    let text = airband_io::files::read_text(&file).ok()??;
    let doc: Value = serde_json::from_str(&text).ok()?;
    doc["oauthAccount"]["emailAddress"].as_str().map(String::from)
}

fn base_command(config_dir: Option<&Path>, credentials_env: &str) -> std::process::Command {
    let mut cmd = airband_io::child::command("claude");
    cmd.current_dir(std::env::temp_dir())
        .env(crate::vars::INTERNAL, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(dir) = config_dir {
        cmd.env("CLAUDE_CONFIG_DIR", dir);
        if !credentials_env.is_empty() {
            cmd.env_remove(credentials_env);
        }
    }
    cmd
}

async fn query_control(config_dir: Option<&Path>, credentials_env: &str) -> Result<Vec<Limit>, String> {
    let mut cmd = base_command(config_dir, credentials_env);
    cmd.args([
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--tools",
        "",
        "--strict-mcp-config",
        "--setting-sources",
        "local",
        "--disable-slash-commands",
        "--no-session-persistence",
    ]);
    let mut child = tokio::process::Command::from(cmd)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Claude Code could not be started: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("Claude Code had no input pipe.")?;
    let stdout = child.stdout.take().ok_or("Claude Code had no output pipe.")?;
    stdin
        .write_all(b"{\"type\":\"control_request\",\"request_id\":\"u1\",\"request\":{\"subtype\":\"get_usage\",\"skip_behaviors\":true}}\n")
        .await
        .map_err(|_| "Claude Code did not take the usage request.".to_string())?;
    stdin.flush().await.ok();
    let mut lines = BufReader::new(stdout).lines();
    while let Some(line) = lines.next_line().await.map_err(|_| "Claude Code's answer could not be read.".to_string())? {
        if let Some(res) = parse_control_usage(&line) {
            return res;
        }
    }
    Err("Claude Code closed without answering usage.".into())
}

async fn query_haiku_turn(config_dir: Option<&Path>, credentials_env: &str) -> Result<Vec<Limit>, String> {
    let mut cmd = base_command(config_dir, credentials_env);
    cmd.stdin(Stdio::null());
    cmd.args([
        "-p",
        "--model",
        "haiku",
        "--output-format",
        "stream-json",
        "--verbose",
        "--tools",
        "",
        "--strict-mcp-config",
        "--setting-sources",
        "local",
        "--disable-slash-commands",
        "--no-session-persistence",
        "--max-turns",
        "1",
        ".",
    ]);
    let mut child = tokio::process::Command::from(cmd)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Claude Code could not be started: {e}"))?;
    let stdout = child.stdout.take().ok_or("Claude Code had no output pipe.")?;
    let mut lines = BufReader::new(stdout).lines();
    let mut found: Vec<Limit> = Vec::new();
    let mut auth_error = false;
    while let Some(line) = lines.next_line().await.map_err(|_| "Claude Code's answer could not be read.".to_string())? {
        if let Some(limits) = parse_rate_limit_event(&line) {
            for l in limits {
                if let Some(slot) = found.iter_mut().find(|x| x.name == l.name) {
                    *slot = l;
                } else {
                    found.push(l);
                }
            }
        } else if line.contains("authentication_failed") || line.contains("invalid_grant") || line.contains("Not logged in") {
            auth_error = true;
        }
    }
    drop(child.wait().await);
    if !found.is_empty() {
        Ok(found)
    } else if auth_error {
        Err("Sign in again with airband accounts add on the computer, then select the account.".into())
    } else {
        Err("Claude Code did not report usage.".into())
    }
}

/// Query Claude Code rate limits through the official `claude` binary.
/// When `force_turn` is true (such as right after a window's reset time has passed or during a token keepalive),
/// runs a minimal Haiku turn so Claude refreshes the session/token and resets expired windows cleanly back to 0%;
/// otherwise tries the zero-token `get_usage` control request first (~375 ms) and falls back to Haiku if needed.
pub(crate) fn query(config_dir: Option<&Path>, credentials_env: &str, force_turn: bool) -> Result<Vec<Limit>, String> {
    let dir = config_dir.map(Path::to_path_buf);
    let cred_env = credentials_env.to_string();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| "Usage could not be checked.".to_string())?;
        rt.block_on(async {
            if !force_turn
                && let Ok(Ok(limits)) = tokio::time::timeout(CONTROL_TIMEOUT, query_control(dir.as_deref(), &cred_env)).await
            {
                return Ok(limits);
            }
            tokio::time::timeout(TURN_TIMEOUT, query_haiku_turn(dir.as_deref(), &cred_env))
                .await
                .map_err(|_| "Claude Code took too long to check usage.".to_string())?
        })
    })
    .join()
    .unwrap_or_else(|_| Err("Usage could not be checked.".into()))
}

/// Ask `claude auth status --json` who is signed in, when local `.claude.json` does not say.
pub(crate) fn auth_status_email(config_dir: Option<&Path>, credentials_env: &str) -> Option<String> {
    let mut cmd = base_command(config_dir, credentials_env);
    cmd.stdin(Stdio::null()).args(["auth", "status", "--json"]);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    if v["loggedIn"].as_bool() != Some(true) {
        return None;
    }
    v["email"].as_str().filter(|s| !s.is_empty()).map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_rate_limit_event_with_unified_windows() {
        let line = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1799020800,"rateLimitType":"seven_day","unifiedWindows":{"seven_day":{"utilization":0.03,"resetsAt":1799020800,"status":"allowed"},"five_hour":{"utilization":0.42,"resetsAt":1798500000,"status":"allowed"}}}}"#;
        let got = parse_rate_limit_event(line).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].name.as_str(), got[0].resets_at), ("week", Some(1_799_020_800_000)));
        assert!((got[0].used - 0.03).abs() < 1e-9);
        assert_eq!((got[1].name.as_str(), got[1].resets_at), ("5 hours", Some(1_798_500_000_000)));
        assert!((got[1].used - 0.42).abs() < 1e-9);
    }

    #[test]
    fn parses_top_level_rejected_rate_limit_event() {
        let line = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1799020800,"rateLimitType":"five_hour"}}"#;
        let got = parse_rate_limit_event(line).unwrap();
        assert_eq!(got, vec![Limit { name: "5 hours".into(), used: 1.0, resets_at: Some(1_799_020_800_000) }]);
    }

    #[test]
    fn parses_control_response_get_usage() {
        let line = r#"{"type":"control_response","response":{"subtype":"success","request_id":"u1","response":{"rate_limits_available":true,"rate_limits":{"five_hour":null,"seven_day":{"utilization":3,"resets_at":"2027-01-04T00:00:00+00:00"}}}}}"#;
        let got = parse_control_usage(line).unwrap().unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "week");
        assert!((got[0].used - 0.03).abs() < 1e-9);
        assert!(got[0].resets_at.is_some());
    }
}
