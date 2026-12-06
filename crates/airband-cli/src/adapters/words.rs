//! A coding tool's row's words for its own tools (`with.tools`, by the name the tool calls each, or the
//! protocol's kind of call for a tool held through the Agent Client Protocol): what one is doing, what it asks
//! leave for, what it touches, and its part. Read the same way whatever path a call came by.
use serde_json::Value;

/// What a coding tool's row says about one of its own tools, by the name the tool calls it (`with.tools`):
/// what it is doing (`doing`), what it asks leave for (`asks`), whether it is bookkeeping, and its part
/// (`role`: subagent, question, files, artifact). Null when the row does not list it.
pub(crate) fn tool_use(harness: &str, tool: &str) -> Value {
    super::tool_row(harness).and_then(|t| t.said(airband_core::catalog::ToolKey::Tools)).map_or(Value::Null, |all| all[tool].clone())
}


/// The tools a row gives one of these parts, by their own names.
pub(crate) fn with_role(harness: &str, roles: &[&str]) -> Vec<String> {
    let tools = super::tool_row(harness).and_then(|t| t.said(airband_core::catalog::ToolKey::Tools)).and_then(|all| all.as_object().cloned()).unwrap_or_default();
    tools.into_iter().filter(|(_, v)| v["role"].as_str().is_some_and(|r| roles.contains(&r))).map(|(k, _)| k).collect()
}

/// A row's words for a tool call, filled from what the call was given. `{a}` is the field `a`; `{a|b}` the
/// first of them given; `.file` after it takes a path's own name, `.line` its first line, `.site` an address's
/// site. A list is tried in order and the first whose fields are all given is the one; None when none is.
pub(crate) fn fill(words: &Value, input: &Value) -> Option<String> {
    let one = |t: &str| -> Option<String> {
        let mut out = String::new();
        let mut rest = t;
        while let Some(open) = rest.find('{') {
            let close = open + rest[open..].find('}')?;
            out.push_str(&rest[..open]);
            let inner = &rest[open + 1..close];
            let (fields, how) = inner.split_once('.').unwrap_or((inner, ""));
            let given = fields.split('|').find_map(|f| super::hooks::text(input, f).or_else(|| input[f].as_array().map(|parts| parts.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")).filter(|c| !c.is_empty())))?;
            let made = match how {
                "file" => std::path::Path::new(&given).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(given),
                "line" => given.lines().next()?.to_string(),
                "site" => Some(airband_core::links::site(&given)).filter(|s| !s.is_empty())?.to_string(),
                _ => given,
            };
            out.push_str(&made);
            rest = &rest[close + 1..];
        }
        out.push_str(rest);
        Some(out)
    };
    match words {
        Value::String(t) => one(t),
        Value::Array(list) => list.iter().filter_map(Value::as_str).find_map(one),
        _ => None,
    }
}

