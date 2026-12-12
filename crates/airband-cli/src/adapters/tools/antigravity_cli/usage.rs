use airband_core::radio::Limit;
use serde_json::Value;
use std::process::Stdio;
use tokio::io::AsyncReadExt;

pub(super) fn read(_: &[Option<Vec<u8>>]) -> Result<Vec<Limit>, &'static str> {
    crate::adapters::logins::usage::native(antigravity())
}

async fn antigravity() -> Option<Vec<Limit>> {
    let mut cmd = airband_io::child::command("agy");
    cmd.args(["usage", "--json"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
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
            windows.push(Limit { name: format!("{model} · {window}"), used: (1.0 - left).clamp(0., 1.), resets_at: bucket["reset_time"].as_str().and_then(airband_core::clock::parse_rfc3339) });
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
}
