//! The server supplies completed turns and makes a persistent fork through the chosen turn.
use super::*;
use airband_core::history::{ConversationHistory, ConversationPoint};
use serde_json::json;

pub(super) static HISTORY: crate::adapters::History = crate::adapters::History { read, branch };

fn server() -> Result<Server, String> {
    // Deferring automatic goal continuation on a fork requires this handshake.
    Server::with_experimental_api(true).ok_or_else(|| "The session server is unavailable.".into())
}

fn read(agent: &Agent) -> Result<ConversationHistory, String> {
    turns(&mut server()?, &agent.id)
}

fn turns(server: &mut Server, id: &str) -> Result<ConversationHistory, String> {
    let page = server
        .ask(
            "thread/turns/list",
            json!({"threadId":id,"sortDirection":"desc","itemsView":"summary","limit":40}),
        )
        .ok_or("This server could not list earlier turns.")?;
    let data = page["data"].as_array().ok_or("The server returned no turn list.")?;
    let revision = data.first().and_then(|t| t["id"].as_str()).unwrap_or_default().to_owned();
    let points = data.iter().filter_map(point).collect();
    Ok(ConversationHistory { revision, points })
}

fn point(turn: &Value) -> Option<ConversationPoint> {
    if turn["status"] != "completed" {
        return None;
    }
    let message = turn["items"]
        .as_array()?
        .iter()
        .rev()
        .find(|item| item["type"] == "agentMessage" && item["phase"] != "commentary" && item["moderation"].is_null())?;
    let preview = message["text"].as_str()?.trim();
    if preview.is_empty() {
        return None;
    }
    Some(ConversationPoint {
        id: turn["id"].as_str()?.into(),
        preview: preview.chars().take(180).collect(),
    })
}

fn branch(agent: &Agent, revision: &str, point: &str, _: &str) -> Result<String, String> {
    let mut server = server()?;
    let history = turns(&mut server, &agent.id)?;
    if history.revision != revision || !history.points.iter().any(|p| p.id == point) {
        return Err("The conversation changed. Choose a reply again.".into());
    }
    let fork = server
        .ask("thread/fork", json!({"threadId":agent.id,"lastTurnId":point,"deferGoalContinuation":true}))
        .ok_or("The server could not fork at that turn.")?;
    let id = fork["thread"]["id"]
        .as_str()
        .filter(|id| !id.is_empty() && *id != agent.id)
        .ok_or("The server did not return a new session.")?;
    // Older servers may ignore a newer request field. Check the cutoff before
    // allowing the tower to open the branch or archive its source.
    if turns(&mut server, id)?.revision != point {
        return Err("The server did not confirm the selected turn.".into());
    }
    Ok(id.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_visible_reply_of_a_completed_turn_is_a_choice() {
        let mut turn = json!({"id":"t","status":"completed","items":[{"type":"reasoning","text":"private"},{"type":"agentMessage","phase":"final_answer","text":"reply"}]});
        assert_eq!(point(&turn).unwrap().preview, "reply");
        turn["items"][1]["moderation"] = json!({"status":"hidden"});
        assert!(point(&turn).is_none());
        turn["items"][1]["moderation"] = Value::Null;
        turn["status"] = "failed".into();
        assert!(point(&turn).is_none());
    }
}
