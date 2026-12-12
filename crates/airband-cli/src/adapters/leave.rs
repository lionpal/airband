//! A request for leave as he is asked it, whatever tool it came from and whatever way it came: a hook, a
//! tool's own server, or an agent held through the Agent Client Protocol. One rule for what he reads, and the
//! one set of length rules for every tool.
use airband_core::agent::{Agent, PermissionAsk};
use airband_core::tool_call::ToolCall;
use serde_json::Value;

/// What a call asks leave to do, as he reads it: the thing itself (the command, the file, the address), whole.
/// In its tool's row's words for the call (`words::tool_use(harness, call)["asks"]`) when the row has words for
/// it, filled from what the call was given; a call that does not give what those words need says nothing he
/// could answer, and is not asked. Else in the tool's own words for it (`own`), when it has any. Never a
/// summary made up here.
pub(crate) fn what(harness: &str, call: &str, input: &Value, own: Option<String>) -> Option<String> {
    match &super::words::tool_use(harness, call)["asks"] {
        Value::Null => own,
        words => super::words::fill(words, input),
    }
}

/// A call as typed data, by the name its tool gives it: a tool from a server named as the hook tools name one,
/// `<prefix><mark><server><mark><tool>` ("mcp__airband__send_to_agent", with `mark` from the tool's row), is
/// that server's tool; any other is the tool's own, by that name. With exactly what it was given.
pub(crate) fn call(name: &str, input: &Value, mark: &str) -> ToolCall {
    let parts: Vec<&str> = if mark.is_empty() { vec![name] } else { name.splitn(3, mark).collect() };
    match parts.as_slice() {
        [_, server, tool] if !server.is_empty() && !tool.is_empty() => ToolCall::new(Some(server), tool, input.clone()),
        _ => ToolCall::new(None, name, input.clone()),
    }
}

/// The call a request carries for a radio to draw as itself: one its tool's row has no words for. A call put in
/// the row's words is shown in those, as it always was.
pub(crate) fn unworded(harness: &str, name: &str, call: ToolCall) -> Option<ToolCall> {
    super::words::tool_use(harness, name)["asks"].is_null().then(|| call.bounded())
}

/// What he said when he said no from his phone, for the tool to read.
pub(crate) fn said_no(reason: &str) -> String {
    if reason.is_empty() { "The user said no from the phone.".to_string() } else { format!("The user said no from the phone: {reason}") }
}

/// Where the rest of a request too long to show is: at the tool's own keyboard.
/// Where the rest of a request cut short can be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rest<'a> {
    /// Nowhere it can be pointed to.
    Unsaid,
    /// At the agent's own keyboard.
    AtKeyboard,
    /// On the screen of the tool named.
    OnScreenOf(&'a str),
}

/// Said after how much of it is shown.
impl std::fmt::Display for Rest<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Rest::Unsaid => Ok(()),
            Rest::AtKeyboard => f.write_str(" The rest is at the keyboard."),
            Rest::OnScreenOf(tool) => write!(f, " The rest is on the screen of {tool} itself."),
        }
    }
}

/// The longest thing he is asked to allow from the phone. It is shown whole or not asked there at all.
pub(crate) const SHOWN_WHOLE: usize = 4000;
/// How much of a request's whole input goes with it, for when he wants to see all of it.
const DETAIL: usize = 6000;

/// A request for leave, as he is asked it, whatever tool it came from. `what` finishes "wants to …" and is
/// the thing itself (the command, the file, the address), whole and never cut, because what he reads is what
/// will run: one too long to put in front of him whole on a phone is not asked there at all (nothing comes
/// back), and the tool asks in its own way. `input` is everything the tool said about the request, said as the
/// call's rows and never as JSON; a long one is cut, and says so, with `rest` saying where the rest can be
/// read. `call` is the call itself, typed, for a radio to draw (`unworded`).
pub(crate) fn ask(agent: Agent, tool: &str, what: String, input: &Value, rest: Rest, question: Option<airband_core::agent::Asked>, call: Option<ToolCall>) -> Option<PermissionAsk> {
    if what.chars().count() > SHOWN_WHOLE {
        return None;
    }
    let whole = match &call {
        Some(call) => call.detail(),
        None => ToolCall::new(None, tool, input.clone()).detail(),
    };
    let detail = match whole.chars().count() {
        n if n > DETAIL => format!("{}\n\n(The first 6,000 of {n} characters.{rest})", whole.chars().take(DETAIL).collect::<String>()),
        _ => whole,
    };
    // none of these tools says how long it waits on a request: it waits as long as he takes
    Some(PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent, what, detail, question, until: None, settled_in: None, call })
}

/// The questions an agent asks him in one prompt, as one: a single one as it is, with the answers it offered;
/// several all together, with none to tap (each is then put to him on its own, `adapters::ask_each`). Nothing when
/// there is no question.
pub(crate) fn together(questions: &[airband_core::agent::Asked]) -> Option<airband_core::agent::Asked> {
    match questions {
        [] => None,
        [one] => Some(one.clone()),
        several => Some(airband_core::agent::Asked { text: several.iter().map(|q| q.text.trim()).collect::<Vec<_>>().join("\n\n"), choices: Vec::new(), multiple: false }),
    }
}

/// A request that asks him questions, whatever tool it came from: what it asks is the questions themselves, and
/// `call` and `input` the tool's call that asks them, for the whole of it. Nothing when there is no question, or
/// when they are too long to put in front of him (then they stay at the tool, `rest`).
pub(crate) fn asking(agent: Agent, call: &str, input: &Value, questions: &[airband_core::agent::Asked], rest: Rest) -> Option<PermissionAsk> {
    let whole = together(questions)?;
    ask(agent, call, whole.text.clone(), input, rest, Some(whole), None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_servers_tool_is_its_server_and_tool_and_any_other_the_tools_own() {
        let input = json!({ "to": "a/b", "text": "hi" });
        assert_eq!(call("mcp__airband__send_to_agent", &input, "__"), ToolCall::new(Some("airband"), "send_to_agent", input.clone()));
        assert_eq!(call("mcp__claude_ai_Linear__create_issue", &input, "__"), ToolCall::new(Some("claude_ai_Linear"), "create_issue", input.clone()));
        assert_eq!(call("Bash", &input, "__"), ToolCall::new(None, "Bash", input.clone()));
        // a tool whose row has no mark names no server
        assert_eq!(call("mcp__airband__send_to_agent", &input, ""), ToolCall::new(None, "mcp__airband__send_to_agent", input.clone()));
    }

    #[test]
    fn a_request_to_call_a_tool_says_it_in_words_and_carries_it_typed() {
        let agent = crate::adapters::agent_with("a", "x");
        let input = json!({ "to": "charles's Mac mini/airband three", "text": "Hi \u{2014} run the tests" });
        let typed = call("mcp__airband__send_to_agent", &input, "__");
        let asked = ask(agent, "mcp__airband__send_to_agent", typed.asks(), &input, Rest::AtKeyboard, None, unworded("no-such-tool", "mcp__airband__send_to_agent", typed.clone())).unwrap();
        assert_eq!(asked.what, "write to charles's Mac mini/airband three: Hi \u{2014} run the tests");
        assert_eq!(asked.call, Some(typed));
        assert_eq!(asked.detail, "airband \u{b7} send to agent\nto: charles's Mac mini/airband three\ntext: Hi \u{2014} run the tests");
    }

    #[test]
    fn a_request_is_put_whole_or_not_at_all_and_a_long_input_says_it_was_cut() {
        let agent = || crate::adapters::agent_with("a", "x");
        assert!(ask(agent(), "Bash", "x".repeat(SHOWN_WHOLE + 1), &json!({}), Rest::Unsaid, None, None).is_none());
        let long = ask(agent(), "Bash", "run `x`".into(), &json!({ "command": "y".repeat(7000) }), Rest::AtKeyboard, None, None).unwrap();
        assert!(long.detail.starts_with("Bash\ncommand: yyy") && long.detail.ends_with("characters. The rest is at the keyboard.)"));
    }

    #[test]
    fn what_is_asked_is_the_rows_words_filled_or_nothing_and_with_none_the_tools_own() {
        let input = json!({ "path": "/w/shop/cart.rs" });
        // a tool whose row has no words for the call: its own words, or nothing
        assert_eq!(what("no-such-tool", "Frobnicate", &input, Some(call("Frobnicate", &input, "__").asks())).as_deref(), Some("use Frobnicate with path: /w/shop/cart.rs"));
        assert_eq!(what("no-such-tool", "Frobnicate", &input, Some("tidy the cart".into())).as_deref(), Some("tidy the cart"));
        assert_eq!(what("no-such-tool", "Frobnicate", &input, None), None);
        // words of a row's own for the call, filled; and not filled, nothing, whatever its own words are
        let row = airband_core::catalog::built().tools.iter().find_map(|t| t.with["tools"].as_object()?.iter().find(|(_, v)| v["asks"].as_str().is_some_and(|a| a == "run `{command}`")).map(|(call, _)| (t.id.clone(), call.clone()))).expect("a row with words for running a command");
        assert_eq!(what(&row.0, &row.1, &json!({ "command": "ls" }), None).as_deref(), Some("run `ls`"));
        assert_eq!(what(&row.0, &row.1, &json!({ "cmd": "ls" }), Some("own words".into())), None);
    }
}
