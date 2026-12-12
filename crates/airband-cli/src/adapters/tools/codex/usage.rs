use airband_core::radio::Limit;
use serde_json::Value;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub(super) fn read(_: &[Option<Vec<u8>>]) -> Result<Vec<Limit>, &'static str> {
    crate::adapters::logins::usage::native(codex())
}

async fn codex() -> Option<Vec<Limit>> {
    let mut cmd = airband_io::child::command("codex");
    cmd.arg("app-server").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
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

fn codex_windows(data: &Value) -> Option<Vec<Limit>> {
    let mut windows = Vec::new();
    for field in ["primary", "secondary"] {
        let w = &data[field];
        let Some(used) = w["usedPercent"].as_f64() else { continue };
        let minutes = w["windowDurationMins"].as_u64();
        let name = match minutes {
            Some(10080) => "week".into(),
            Some(m) if m > 0 && m % 60 == 0 => format!("{} hours", m / 60),
            Some(m) => format!("{m} minutes"),
            None => field.into(),
        };
        windows.push((minutes, Limit { name, used: (used / 100.0).clamp(0., 1.), resets_at: w["resetsAt"].as_u64().and_then(|s| s.checked_mul(1000)) }));
    }
    windows.sort_by_key(|(duration, _)| std::cmp::Reverse(*duration));
    Some(windows.into_iter().map(|(_, limit)| limit).collect())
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
}
