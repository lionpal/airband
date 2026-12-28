//! Reading Codex rate limits: fast local tail read from the newest recent session JSONL (<5 ms),
//! falling back to `codex app-server` (`account/rateLimits/read`) when no recent session file exists,
//! a window expired past its reset time, or an inactive saved account is being checked in an isolated `CODEX_HOME`.
use airband_core::radio::Limit;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::UNIX_EPOCH;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const SESSION_TAIL_BYTES: u64 = 64 * 1024;
const SESSION_FRESH_MS: u64 = 15 * 60 * 1000;

pub(super) fn read(_: &[Option<Vec<u8>>]) -> Result<Vec<Limit>, &'static str> {
    if let Some(limits) = read_passive() {
        return Ok(limits);
    }
    query_in(None)
}

/// Fast (<5 ms) read of the active Codex account's rate limits from the tail of its newest recent session JSONL.
pub(crate) fn read_passive() -> Option<Vec<Limit>> {
    let home = crate::adapters::tool_home("codex");
    let switched_at = crate::adapters::logins::last_switched_ms("codex");
    read_recent_session(&home, switched_at, airband_core::clock::now_ms())
}

/// Query Codex rate limits via `codex app-server`, optionally using an isolated `CODEX_HOME` for an inactive
/// saved account.
pub(crate) fn query_in(codex_home: Option<&Path>) -> Result<Vec<Limit>, &'static str> {
    let home = codex_home.map(Path::to_path_buf);
    crate::adapters::logins::usage::native(codex(home))
}

async fn codex(codex_home: Option<PathBuf>) -> Option<Vec<Limit>> {
    let mut cmd = airband_io::child::command("codex");
    cmd.arg("app-server").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    if let Some(dir) = codex_home {
        cmd.env("CODEX_HOME", dir);
    }
    let mut child = tokio::process::Command::from(cmd).kill_on_drop(true).spawn().ok()?;
    let mut input = child.stdin.take()?;
    let mut lines = BufReader::new(child.stdout.take()?).lines();
    input.write_all(b"{\"id\":1,\"method\":\"initialize\",\"params\":{\"clientInfo\":{\"name\":\"airband\",\"version\":\"1\"}}}\n").await.ok()?;
    while let Some(line) = lines.next_line().await.ok()? {
        let message: Value = serde_json::from_str(&line).ok()?;
        match message["id"].as_u64() {
            Some(1) if message.get("result").is_some() => {
                input.write_all(b"{\"method\":\"initialized\"}\n{\"id\":2,\"method\":\"account/rateLimits/read\",\"params\":{}}\n").await.ok()?;
            }
            Some(1) => return None,
            Some(2) => return codex_windows(&message["result"]["rateLimits"]),
            _ => {}
        }
    }
    None
}

/// Read the latest `rate_limits` from the most recently modified Codex session file if it was updated within
/// `SESSION_FRESH_MS`, strictly after `switched_at_ms`, and none of its windows have expired past `resets_at`.
fn read_recent_session(codex_home: &Path, switched_at_ms: u64, now_ms: u64) -> Option<Vec<Limit>> {
    let sessions = codex_home.join("sessions");
    let mut files: Vec<(u64, PathBuf)> = Vec::new();
    collect_recent_jsonl(&sessions, 0, &mut files);
    files.sort_by_key(|(mtime, _)| std::cmp::Reverse(*mtime));
    for (mtime, path) in files.into_iter().take(3) {
        if mtime <= switched_at_ms || now_ms.saturating_sub(mtime) > SESSION_FRESH_MS {
            continue;
        }
        if let Some(limits) = parse_session_tail(&path, now_ms) {
            return Some(limits);
        }
    }
    None
}

fn collect_recent_jsonl(dir: &Path, depth: u8, out: &mut Vec<(u64, PathBuf)>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = airband_io::files::entries(dir) else { return };
    for path in entries {
        if path.is_dir() {
            collect_recent_jsonl(&path, depth + 1, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl")
            && let Ok(meta) = airband_io::files::metadata(&path)
            && let Ok(modified) = meta.modified()
            && let Ok(dur) = modified.duration_since(UNIX_EPOCH)
        {
            out.push((dur.as_millis() as u64, path));
        }
    }
}

fn parse_session_tail(path: &Path, now_ms: u64) -> Option<Vec<Limit>> {
    let len = airband_io::files::metadata(path).ok()?.len();
    let start = len.saturating_sub(SESSION_TAIL_BYTES);
    let mut latest: Option<Vec<Limit>> = None;
    let _ = crate::adapters::lines::whole_lines(path, start, len, crate::adapters::lines::From::Anywhere, |raw| {
        let Ok(line) = std::str::from_utf8(raw) else { return };
        if !line.contains("\"rate_limits\"") {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { return };
        if v["type"].as_str() != Some("event_msg") || v["payload"]["type"].as_str() != Some("token_count") {
            return;
        }
        if let Some(limits) = codex_windows(&v["payload"]["rate_limits"]) {
            latest = Some(limits);
        }
    });
    let limits = latest?;
    if limits.is_empty() || limits.iter().any(|l| l.resets_at.is_some_and(|r| r <= now_ms)) {
        return None;
    }
    Some(limits)
}

/// Parses both `app-server` camelCase (`usedPercent`, `windowDurationMins`, `resetsAt`) and session-log
/// snake_case (`used_percent`, `window_minutes`, `resets_at`) rate limit objects.
fn codex_windows(data: &Value) -> Option<Vec<Limit>> {
    let mut windows = Vec::new();
    for field in ["primary", "secondary"] {
        let w = &data[field];
        let Some(used) = w.get("usedPercent").or_else(|| w.get("used_percent")).and_then(Value::as_f64) else { continue };
        let minutes = w.get("windowDurationMins").or_else(|| w.get("window_minutes")).and_then(Value::as_u64);
        let name = match minutes {
            Some(10080) => "week".into(),
            Some(m) if m > 0 && m % 60 == 0 => format!("{} hours", m / 60),
            Some(m) => format!("{m} minutes"),
            None => field.into(),
        };
        let resets_at = w
            .get("resetsAt")
            .or_else(|| w.get("resets_at"))
            .and_then(Value::as_u64)
            .filter(|&s| s > 0)
            .and_then(|s| if s < 10_000_000_000 { s.checked_mul(1000) } else { Some(s) });
        windows.push((minutes, Limit { name, used: (used / 100.0).clamp(0., 1.), resets_at }));
    }
    windows.sort_by_key(|(duration, _)| std::cmp::Reverse(*duration));
    let out: Vec<Limit> = windows.into_iter().map(|(_, limit)| limit).collect();
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_windows_keep_the_units_and_missing_resets() {
        let data = serde_json::from_str(r#"{"primary":{"usedPercent":5,"resetsAt":100,"windowDurationMins":10080},"secondary":null}"#).unwrap();
        let codex = codex_windows(&data).unwrap();
        assert_eq!((codex[0].used, codex[0].resets_at), (0.05, Some(100000)));
    }

    #[test]
    fn parses_recent_session_jsonl_tail_and_ignores_stale_or_pre_switch_logs() {
        let dir = std::env::temp_dir().join(format!("airband-codex-usage-{}", crate::config::random_hex(4)));
        let day = dir.join("sessions/2026/12/28");
        std::fs::create_dir_all(&day).unwrap();
        let future_secs = (airband_core::clock::now_ms() / 1000) + 3600;
        let line = format!(
            r#"{{"type":"event_msg","payload":{{"type":"token_count","rate_limits":{{"primary":{{"used_percent":58.0,"window_minutes":10080,"resets_at":{future_secs}}},"secondary":null}}}}}}"#
        );
        std::fs::write(day.join("rollout.jsonl"), format!("{line}\n")).unwrap();
        let now = airband_core::clock::now_ms() + 1000;
        let got = read_recent_session(&dir, 0, now).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "week");
        assert!((got[0].used - 0.58).abs() < 1e-9);
        // After an account switch newer than the file's mtime, fall back instead of reading the old account's log.
        assert!(read_recent_session(&dir, now + 60_000, now + 60_001).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
