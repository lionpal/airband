//! Resume through a completed assistant reply. Walk parent links from the current
//! leaf so old branches, tool results and side conversations never become choices.
use super::*;
use airband_core::history::{ConversationHistory, ConversationPoint};
use std::collections::HashMap;

pub(super) static HISTORY: crate::adapters::History = crate::adapters::History { read, branch };

fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes()
            .enumerate()
            .all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() })
}

fn path(agent: &Agent) -> Result<std::path::PathBuf, String> {
    if !uuid(&agent.id) {
        return Err("Invalid session id.".into());
    }
    transcript_of(&claude_home(), &agent.id)
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "Its recent conversation could not be read.".into())
}

fn read(agent: &Agent) -> Result<ConversationHistory, String> {
    let path = path(agent)?;
    let size = airband_io::files::metadata(&path).map_err(|e| e.to_string())?.len();
    let most = 4 * 1024 * 1024;
    let tail = airband_io::files::read_part(&path, size.saturating_sub(most), most).map_err(|e| e.to_string())?;
    Ok(points(&String::from_utf8_lossy(&tail), &agent.id))
}

/// Write a fresh native session before returning, so it can be resumed even if the
/// tower stops before its first turn. Only the selected reply and its ancestors travel.
fn branch(agent: &Agent, revision: &str, point: &str, destination: &str) -> Result<String, String> {
    let source = path(agent)?;
    if !uuid(destination) {
        return Err("Invalid session id.".into());
    }
    const MAX: u64 = 64 * 1024 * 1024;
    let bytes = airband_io::files::read_part(&source, 0, MAX + 1).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX {
        return Err("This session is too large to branch.".into());
    }
    let lines = std::str::from_utf8(&bytes).map_err(|_| "Its transcript could not be read.")?;
    let new = branch_lines(lines, &agent.id, revision, point, destination)?;
    airband_io::files::write_new_keeping(&source.with_file_name(format!("{destination}.jsonl")), new).map_err(|e| e.to_string())?;
    Ok(destination.to_string())
}

fn branch_lines(lines: &str, source: &str, revision: &str, point: &str, destination: &str) -> Result<Vec<u8>, String> {
    let current = points(lines, source);
    if current.revision != revision || !current.points.iter().any(|p| p.id == point) {
        return Err("The conversation changed. Choose a reply again.".into());
    }
    let mut next = Some(point.to_owned());
    let mut kept = Vec::new();
    for line in lines.lines().rev() {
        let Ok(mut row) = serde_json::from_str::<Value>(line) else { continue };
        if row["sessionId"] != source || row["uuid"].as_str() != next.as_deref() {
            continue;
        }
        next = row["parentUuid"].as_str().map(String::from);
        row["sessionId"] = destination.into();
        kept.push(serde_json::to_vec(&row).map_err(|e| e.to_string())?);
        if next.is_none() {
            break;
        }
    }
    if next.is_some() {
        return Err("The beginning of this conversation is unavailable.".into());
    }
    let mut bytes = Vec::new();
    for row in kept.into_iter().rev() {
        bytes.extend(row);
        bytes.push(b'\n');
    }
    Ok(bytes)
}

fn points(lines: &str, session: &str) -> ConversationHistory {
    let mut records = HashMap::new();
    let mut revision = String::new();
    for row in lines.lines().filter_map(|s| serde_json::from_str::<Value>(s).ok()) {
        if row["sessionId"] != session || row["isSidechain"] == true || row.get("parentUuid").is_none() {
            continue;
        }
        let Some(id) = row["uuid"].as_str().filter(|s| uuid(s)) else { continue };
        let preview = (row["type"] == "assistant" && row["isApiErrorMessage"] != true && row["message"]["stop_reason"] == "end_turn")
            .then(|| row["message"]["content"].as_array()?.iter().find(|p| p["type"] == "text")?["text"].as_str())
            .flatten()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(180).collect::<String>());
        revision = id.into();
        records.insert(revision.clone(), (row["parentUuid"].as_str().map(String::from), preview));
    }
    let mut points = Vec::new();
    let mut cursor = Some(revision.clone());
    while let Some(id) = cursor {
        let Some((parent, preview)) = records.remove(&id) else { break };
        if let Some(preview) = preview {
            points.push(ConversationPoint { id, preview });
            if points.len() == 40 {
                break;
            }
        }
        cursor = parent;
    }
    ConversationHistory { revision, points }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(i: u8) -> String {
        format!("00000000-0000-4000-8000-{i:012x}")
    }

    fn reply(i: u8, parent: Option<u8>, text: &str) -> Value {
        serde_json::json!({"type":"assistant", "sessionId":id(99), "parentUuid":parent.map(id), "uuid":id(i),
            "message":{"stop_reason":"end_turn","content":[{"type":"thinking","thinking":"hidden"},{"type":"text","text":text}]}})
    }

    #[test]
    fn branch_stops_at_selected_reply_and_survives_an_ordinary_resume() {
        let root = serde_json::json!({"type":"user","uuid":id(1),"sessionId":id(99),"parentUuid":null,"message":{"role":"user","content":"start"}});
        let mut tool = reply(5, Some(3), "tool call");
        tool["message"]["stop_reason"] = "tool_use".into();
        let mut side = reply(7, Some(6), "side");
        side["isSidechain"] = true.into();
        let rows = [
            root,
            reply(2, Some(1), "abandoned"),
            reply(3, Some(1), "selected"),
            tool,
            reply(6, Some(5), "later"),
            side,
        ];
        let original = rows.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
        let current = points(&original, &id(99));
        assert_eq!(current.revision, id(6));
        assert_eq!(current.points.iter().map(|p| p.preview.as_str()).collect::<Vec<_>>(), ["later", "selected"]);
        let snapshot = branch_lines(&original, &id(99), &id(6), &id(3), &id(88)).unwrap();
        let fork = std::str::from_utf8(&snapshot).unwrap();
        let rows: Vec<Value> = fork.lines().map(|s| serde_json::from_str(s).unwrap()).collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["message"]["content"], "start");
        assert_eq!(rows[1]["parentUuid"], id(1));
        assert_eq!(points(fork, &id(88)).points[0].preview, "selected");
        assert!(branch_lines(&original, &id(99), &id(3), &id(3), &id(88)).is_err());
        assert!(branch_lines(&original, &id(99), &id(6), &id(2), &id(88)).is_err());
        assert!(branch_lines(&reply(3, Some(1), "missing root").to_string(), &id(99), &id(3), &id(3), &id(88)).is_err());
    }
}
