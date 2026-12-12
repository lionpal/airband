use airband_core::radio::Limit;
use serde_json::Value;
use std::time::Duration;

pub(super) fn read(places: &[Option<Vec<u8>>]) -> Result<Vec<Limit>, &'static str> {
    let key = places.iter().flatten().filter_map(|p| serde_json::from_slice::<Value>(p).ok()).find_map(|auth| {
        ["opencode-go", "opencode"].iter().find_map(|id| {
            let entry = &auth[*id];
            (entry["type"] == "api").then(|| entry["key"].as_str()).flatten().map(str::to_owned)
        })
    }).ok_or("No OpenCode Go usage is available for this login.")?;
    let request = airband_io::http::Ask::get("https://opencode.ai/inference/go/v1/usage").header("authorization", airband_core::token::as_bearer(&key));
    let mut response = airband_io::http::Client::new(Duration::from_secs(20)).send(request).map_err(|_| "OpenCode usage could not be reached.")?;
    match response.status().as_u16() {
        200 => go_windows(&response.body_mut().read_json().map_err(|_| "OpenCode usage could not be read.")?).ok_or("OpenCode returned no usage windows."),
        403 => Err("Go usage is unavailable for this OpenCode key."),
        _ => Err("OpenCode usage could not be read."),
    }
}

fn go_windows(data: &Value) -> Option<Vec<Limit>> {
    let usage = data.get("usage")?;
    Some([("monthly", "month"), ("weekly", "week"), ("rolling", "5 hours")].into_iter().filter_map(|(key, name)| {
        let window = &usage[key];
        Some(Limit { name: name.into(), used: (window["percent"].as_f64()? / 100.0).clamp(0., 1.), resets_at: window["resetsAt"].as_str().and_then(airband_core::clock::parse_rfc3339) })
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_windows_keep_the_units_and_missing_resets() {
        let data = serde_json::from_str(r#"{"usage":{"weekly":{"percent":0,"resetsAt":"1970-01-02T00:00:00Z"},"rolling":{"status":"unknown"}}}"#).unwrap();
        let go = go_windows(&data).unwrap();
        assert_eq!((go.len(), go[0].used, go[0].resets_at), (1, 0., Some(86400000)));
    }
}
