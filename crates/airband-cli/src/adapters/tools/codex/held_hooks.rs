//! The holder already reports the conversation and asks for approvals. Our hooks return immediately
//! in that case, but Codex on Windows still starts PowerShell for each one. Tell codex-acp to skip
//! those commands for this launch. Leave terminal sessions and the user's files alone.
use crate::adapters::hooks::File;
use serde_json::{Value, json};

pub(super) fn prepare(command: &mut std::process::Command) {
    // An existing configuration belongs to the caller. Keep the ordinary quiet hooks in that case.
    if !cfg!(windows) || std::env::var_os("CODEX_CONFIG").is_some() {
        return;
    }
    if let Some(file) = super::hooks_file()
        && let Ok(doc) = airband_io::foreign::Foreign::<Value>::open(&file.path)
        && let Some(config) = settings(&file, &doc.value)
    {
        command.env("CODEX_CONFIG", config);
    }
}

/// Codex names a hook by source path, event in snake case, group index and command index.
/// Count every group and command, including ones put there by someone else.
fn settings(file: &File, doc: &Value) -> Option<String> {
    let path = file.path.to_str()?;
    let hooks = doc.get("hooks")?.as_object()?;
    let mut state = serde_json::Map::new();
    for on in &file.events {
        let Some(groups) = hooks.get(on.event).and_then(Value::as_array) else { continue };
        let mut event = String::new();
        for letter in on.event.chars() {
            if letter.is_ascii_uppercase() && !event.is_empty() {
                event.push('_');
            }
            event.push(letter.to_ascii_lowercase());
        }
        for (i, group) in groups.iter().enumerate() {
            for (j, hook) in group.get("hooks")?.as_array()?.iter().enumerate() {
                if hook["type"] == "command" && file.is_ours(hook) {
                    state.insert(format!("{path}:{event}:{i}:{j}"), json!({"enabled": false}));
                }
            }
        }
    }
    if state.is_empty() {
        return None;
    }
    Some(json!({"hooks": {"state": state}}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::hooks::{self, Shape, Shell};

    #[test]
    fn only_our_own_commands_are_quiet_in_the_held_session() {
        let file = File { name: super::super::NAME, path: "some folder/hooks.json".into(), events: hooks::wanted(super::super::HOOKS), shape: Shape::Common, shell: Shell::Own };
        let his = json!({"type": "command", "command": "notify"});
        let ours = json!({"type": "command", "command": format!("airband hook {} {}", file.name, hooks::OURS)});
        let doc = json!({"hooks": {
            "UserPromptSubmit": [{"hooks": [his]}, {"hooks": [his, ours]}],
            "Stop": [{"hooks": [ours, his]}],
            "PermissionRequest": [{"hooks": [his]}]
        }});
        let config: Value = serde_json::from_str(&settings(&file, &doc).unwrap()).unwrap();
        assert_eq!(config, json!({"hooks": {"state": {
            "some folder/hooks.json:user_prompt_submit:1:1": {"enabled": false},
            "some folder/hooks.json:stop:0:0": {"enabled": false}
        }}}));
        assert!(settings(&file, &json!({"hooks": {"Stop": [{"hooks": [his]}]}})).is_none());
        assert!(settings(&file, &json!({"hooks": {"Stop": [null]}})).is_none());
    }
}
