//! Apply a terminal thread's permissions for subsequent turns through its own app server.
use super::{Server, NAME};
use airband_core::settings::{Changes, Role, Setting, SettingChoice};
use serde_json::{Value, json};

pub(super) static ACCESS: crate::adapters::TerminalAccess = crate::adapters::TerminalAccess { read, set };

// Keep the wire policy explicit. Unknown combinations (including extra writable roots) are custom.
fn preset(id: &str) -> Option<(&'static str, Value)> {
    let (name, approval, reviewer, sandbox) = match id {
        "read-only" => ("Read only", "on-request", "user", json!({"type":"readOnly","networkAccess":false})),
        "workspace-write" => ("Workspace write", "on-request", "user", workspace()),
        "agent" => ("Approve for me", "on-request", "auto_review", workspace()),
        "agent-full-access" => ("Full Access", "never", "user", json!({"type":"dangerFullAccess"})),
        _ => return None,
    };
    Some((name, json!({"approvalPolicy":approval,"approvalsReviewer":reviewer,"sandboxPolicy":sandbox})))
}

fn workspace() -> Value {
    json!({"type":"workspaceWrite","networkAccess":false,"writableRoots":[],"excludeTmpdirEnvVar":false,"excludeSlashTmp":false})
}

fn loaded(thread: &str) -> Option<Server> {
    let mut server = Server::with_experimental_api(true)?;
    let response = server.ask("thread/read", json!({"threadId": thread}))?;
    let found = &response["thread"];
    (found["id"] == thread && found["parentThreadId"].is_null() && matches!(found["status"]["type"].as_str(), Some("active" | "idle" | "systemError"))).then_some(server)
}

fn read(thread: &str) -> Option<Setting> {
    let state = loaded(thread)?.ask("thread/resume", json!({"threadId":thread,"excludeTurns":true}))?;
    if state["thread"]["id"] != thread || state["sandbox"].is_null() { return None; }
    setting(&state)
}

fn setting(state: &Value) -> Option<Setting> {
    let row = crate::adapters::tool_row(NAME)?.settings.iter().find(|r| r.role == Role::Access)?;
    let current = json!({"approvalPolicy":state["approvalPolicy"],"approvalsReviewer":state["approvalsReviewer"],"sandboxPolicy":state["sandbox"]});
    let mut now = None;
    let mut shown = Some("Custom".into());
    let mut choices = Vec::new();
    for id in ["read-only", "workspace-write", "agent", "agent-full-access"] {
        let (name, policy) = preset(id)?;
        if policy == current {
            now = Some(id.to_string());
            shown = Some(name.to_string());
        }
        choices.push(SettingChoice { id: id.into(), name: name.into(), widest: row.widest.iter().any(|v| v == id) });
    }
    Some(Setting { id: row.id.clone(), role: row.role, name: "Permissions (next turn)".into(), now, shown, choices, changes: Changes::Live })
}

fn set(thread: &str, value: &str) -> Result<(), String> {
    let (_, mut request) = preset(value).ok_or("Unknown Codex permissions.")?;
    let mut server = loaded(thread).ok_or("This Codex thread is no longer running.")?;
    request["threadId"] = Value::from(thread);
    server.ask("thread/settings/update", request).ok_or("Codex declined the permission change.")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_access_requires_both_a_verified_policy_and_confirmation() {
        let mut reply = json!({"approvalPolicy":"never","approvalsReviewer":"user","sandbox":{"type":"dangerFullAccess"}});
        let full = setting(&reply).unwrap();
        assert_eq!(full.now.as_deref(), Some("agent-full-access"));
        assert!(airband_core::settings::needs_confirm(&full, "agent-full-access"));
        reply["approvalPolicy"] = Value::from("on-request");
        assert!(setting(&reply).unwrap().now.is_none());
        reply["sandbox"] = workspace();
        reply["sandbox"]["writableRoots"] = json!(["/extra"]);
        assert!(setting(&reply).unwrap().now.is_none());
    }
}
