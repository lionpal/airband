//! A request for leave to call a tool, as a host is given it: the call drawn as itself, never what it was given
//! as JSON text.
use crate::chat::chat;
use crate::desk::ChatCall;
use serde_json::{Value, json};

/// A request's line as a tower sends it, waiting or over, carrying the call it asks to make.
fn line(text: &str, call: Value, ended: Option<Value>) -> crate::ChatMessage {
    let mut m = json!({ "seq": 1, "id": "m1", "at": 1, "from": "airband 1", "group": "airband", "kind": "needs-you", "text": text, "options": ["Allow", "Deny"], "permission": true, "open": true, "call": call });
    if let Some(ended) = ended {
        m["ended"] = ended;
    }
    chat(serde_json::from_value(m).unwrap())
}

fn no_json(card: &ChatCall) {
    let rows = card.rows.iter().flat_map(|r| [r.key.clone(), r.value.clone()]);
    for said in [card.title.clone(), card.said.clone()].into_iter().chain(card.sentence.clone()).chain(card.text.clone()).chain(rows) {
        assert!(!said.contains("{\"") && !said.contains("\":"), "{said}");
    }
}

#[test]
fn a_message_to_another_agent_is_drawn_as_a_line_between_agents_waiting_and_over() {
    let call = json!({ "server": "airband", "tool": "send_to_agent", "input": { "to": "charles's Mac mini/airband three", "text": "Hi \u{2014} can you run the UI tests?" } });
    let waiting = line("Wants to write to charles's Mac mini/airband three: Hi \u{2014} can you run the UI tests? Allow?", call.clone(), None);
    let card = waiting.call.clone().expect("the call is drawn as itself");
    assert_eq!((card.server.as_deref(), card.tool.as_str(), card.title.as_str()), (Some("airband"), "send_to_agent", "airband \u{b7} send to agent"));
    assert_eq!(card.reader.as_ref().map(|r| r.name.as_str()), Some("charles's Mac mini/airband three"));
    assert_eq!(card.text.as_deref(), Some("Hi \u{2014} can you run the UI tests?"));
    assert_eq!(card.said, "Wants to send this to another agent. Allow?");
    assert!(card.rows.is_empty() && card.sentence.is_none());
    // the writer is the agent that asked, as for any line
    assert_eq!(waiting.writer.name, "airband 1");
    no_json(&card);
    // over: the same card, saying how it ended, with nothing to tap
    let over = line("Wants to write to charles's Mac mini/airband three: Hi. Answered in Claude Code.", call, Some(json!({ "how": "allowed", "asked": "Wants to write to charles's Mac mini/airband three: Hi.", "on": "pc" })));
    let card = over.call.expect("kept once it is over");
    assert_eq!(card.said, "Wants to send this to another agent. Allowed on your PC.");
    assert!(over.options.is_empty() && !over.permission);
    no_json(&card);
}

#[test]
fn airbands_other_tools_each_have_their_sentence_or_files() {
    let card = |tool: &str, input: Value| line("x", json!({ "server": "airband", "tool": tool, "input": input }), None).call.unwrap();
    let start = card("start_agent", json!({ "computer": "studio", "team": "shop", "text": "Run the tests." }));
    assert_eq!((start.sentence.as_deref(), start.text.as_deref()), (Some("Start an agent in shop on studio."), Some("Run the tests.")));
    let sent = card("send_to_user", json!({ "files": ["/w/shot.png", "C:\\w\\log.txt"], "caption": "the build" }));
    assert_eq!((sent.files.clone(), sent.text.as_deref(), sent.sentence.clone()), (vec!["shot.png".to_string(), "log.txt".to_string()], Some("the build"), None));
    for (tool, input, said) in [("get_task", json!({ "task": "t1" }), "Check on task t1."), ("list_agents", json!({}), "List your agents."), ("cancel_task", json!({ "task": "t1" }), "Take back task t1."), ("move_session", json!({ "from": "studio/shop 2" }), "Move studio/shop 2 to this computer.")] {
        let c = card(tool, input);
        assert_eq!(c.sentence.as_deref(), Some(said));
        assert!(c.rows.is_empty());
        no_json(&c);
    }
}

#[test]
fn any_other_servers_tool_is_its_title_and_rows_and_a_huge_argument_is_cut() {
    let huge = "y".repeat(50_000);
    let call = json!({ "server": "chrome-devtools", "tool": "evaluate_script", "input": { "function": format!("() => {{\n{huge}\n}}"), "args": [1, 2], "page": { "id": 3, "reload": false }, "url": "https://example.com", "extra": "e" } });
    let card = line("Wants to use chrome-devtools \u{b7} evaluate script. Allow?", call, None).call.unwrap();
    assert_eq!(card.title, "chrome-devtools \u{b7} evaluate script");
    assert_eq!(card.said, "Wants to use this tool. Allow?");
    let rows: Vec<(&str, &str)> = card.rows.iter().map(|r| (r.key.as_str(), r.value.as_str())).collect();
    assert_eq!(rows, [("function", "() => {"), ("args", "1, 2"), ("page.id", "3"), ("page.reload", "no"), ("url", "https://example.com"), ("extra", "e")]);
    assert!(card.rows[0].cut, "the rest of a long argument is not on the card");
    assert!(card.rows.iter().all(|r| r.value.chars().count() <= airband_core::tool_call::ROW_LONGEST));
    // past a few rows the card folds
    assert_eq!(card.folded, 4);
    let one = crate::desk::call_card(Some("db".into()), "load".into(), json!({ "rows": huge }).to_string()).unwrap();
    assert!(one.rows[0].cut && one.rows[0].value.chars().count() <= airband_core::tool_call::ROW_LONGEST);
}

#[test]
fn a_line_with_no_call_has_no_card() {
    let m: airband_core::radio::Message = serde_json::from_value(json!({ "seq": 1, "id": "m1", "at": 1, "from": "a", "group": "g", "kind": "report", "text": "done" })).unwrap();
    assert!(chat(m).call.is_none());
}
