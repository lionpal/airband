use airband_core::radio::Limit;
use serde_json::Value;
use std::process::Stdio;
use tokio::io::AsyncReadExt;

pub(super) fn read(_: &[Option<Vec<u8>>]) -> Result<Vec<Limit>, &'static str> {
    crate::adapters::logins::usage::native(antigravity())
}

/// Its `/usage` command run headless: answered by the tool itself, with no turn of a model and no conversation
/// kept, and given by every version (an `agy usage` subcommand is refused by older ones, 1.5.15 among them).
async fn antigravity() -> Option<Vec<Limit>> {
    let mut cmd = airband_io::child::command("agy");
    cmd.args(["-p", "/usage", "--output-format", "json"]).current_dir(std::env::temp_dir()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = tokio::process::Command::from(cmd).kill_on_drop(true).spawn().ok()?;
    let mut bytes = Vec::new();
    child.stdout.take()?.take(1024 * 1024).read_to_end(&mut bytes).await.ok()?;
    if !child.wait().await.ok()?.success() { return None }
    gemini_windows(&serde_json::from_slice(&bytes).ok()?)
}

fn gemini_windows(data: &Value) -> Option<Vec<Limit>> {
    let mut windows = Vec::new();
    for group in data.pointer("/command/data/groups")?.as_array()? {
        let (Some(model), Some(buckets)) = (group["name"].as_str(), group["buckets"].as_array()) else { continue };
        for bucket in buckets {
            let (Some(name), Some(left)) = (bucket["name"].as_str(), bucket["remaining_fraction"].as_f64()) else { continue };
            let window = name.strip_suffix(" Limit Remaining").unwrap_or(name);
            // a window with nothing used gives 1970-01-01 for its reset: no reset at all
            windows.push(Limit { name: format!("{model} · {window}"), used: (1.0 - left).clamp(0., 1.), resets_at: bucket["reset_time"].as_str().and_then(airband_core::clock::parse_rfc3339).filter(|at| *at > 0) });
        }
    }
    Some(windows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_windows_keep_the_units_and_missing_resets() {
        let data = serde_json::from_str(r#"{"command":{"data":{"groups":[{"name":"Gemini","buckets":[{"name":"Weekly Limit Remaining","remaining_fraction":0.75},{"name":"missing"}]}]}}}"#).unwrap();
        let agy = gemini_windows(&data).unwrap();
        assert_eq!((agy.len(), agy[0].name.as_str(), agy[0].used, agy[0].resets_at), (1, "Gemini · Weekly", 0.25, None));
    }

    /// What `agy -p /usage --output-format json` gives (1.5.15): the windows sit under its command, beside the turn
    /// it did not take.
    #[test]
    fn the_headless_usage_answer_is_read() {
        let data = serde_json::from_str(r#"{"conversation_id":"","status":"SUCCESS","response":"","num_turns":0,"command":{"name":"usage","data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"w","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.93,"reset_time":"2026-12-19T01:39:26Z"},{"name":"Five Hour Limit Remaining","remaining_fraction":0.86}]},{"name":"Claude and GPT models","buckets":[{"name":"Weekly Limit Remaining","remaining_fraction":1}]}]}}}"#).unwrap();
        let agy = gemini_windows(&data).unwrap();
        assert_eq!(agy.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Gemini Models · Weekly", "Gemini Models · Five Hour", "Claude and GPT models · Weekly"]);
        assert!((agy[0].used - 0.07).abs() < 1e-9 && agy[0].resets_at.is_some());
        let untouched = serde_json::from_str(r#"{"command":{"data":{"groups":[{"name":"Claude and GPT models","buckets":[{"name":"Weekly Limit Remaining","remaining_fraction":1,"reset_time":"1970-01-01T00:00:00Z"}]}]}}}"#).unwrap();
        assert_eq!(gemini_windows(&untouched).unwrap()[0].resets_at, None, "1970 is no reset");
    }
}
