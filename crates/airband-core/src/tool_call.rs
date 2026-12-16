//! A call an agent makes to one of its tools, as typed data: the server the tool is from, the tool's own name,
//! and what it was given. A request for leave to make a call that has no words of its own row carries it, so a
//! radio draws the call itself and never its input as JSON text. airband's own tools have known arguments,
//! and each is said its own way; any other is its title and its arguments as short rows.
//!
//! Every word said of a call is here, made from what is typed of it: a radio, the tower and the hosts say the
//! same.
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A call to a tool, as its adapter read it from the tool's own report.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ToolCall {
    /// The server the tool is from, by the name the agent's tool gives it ("airband"), when it is a server's
    /// tool. Nothing for a tool of the coding tool's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// The tool, by its own name: "send_to_agent", "Bash".
    pub tool: String,
    /// What it was given, as the tool's own report has it (cut to [`ToolCall::bounded`] once it is kept).
    #[serde(default)]
    pub input: Value,
}

/// The name airband's own server goes by in every coding tool it puts itself in.
pub const AIRBAND: &str = "airband";

/// How many of a call's rows a card shows before it folds the rest away.
pub const ROWS_FOLDED: u32 = 4;
/// The longest a row's value is shown on a card, in characters: a line.
pub const ROW_LONGEST: usize = 80;
/// The longest any text of a call is kept and sent, in characters: what a request for leave is put whole up to.
pub const KEPT_LONGEST: usize = 4000;
/// The most items of a list, and keys of an object, a call keeps of what it was given.
const KEPT_MOST: usize = 64;
/// How deep into what it was given a call is kept and shown.
const DEEPEST: usize = 6;

/// One of airband's own tools, with what it was given: each is said its own way.
#[derive(Debug, Clone, PartialEq)]
pub enum Ours {
    /// A message to another agent: who to (`<computer>/<agent>`, or a name alone), and its words.
    SendToAgent { to: String, text: String },
    /// A new agent started on another computer, in a team there, with its first instruction.
    StartAgent { computer: String, team: String, text: String },
    /// Files sent to him, by their paths, with words to go with them.
    SendToUser { files: Vec<String>, caption: Option<String> },
    /// A task it sent, looked at.
    GetTask { task: String },
    /// His agents, listed.
    ListAgents,
    /// An agent's session brought from another computer to this one: with its branch and work, into a folder.
    MoveSession { from: String, workspace: bool, into: Option<String> },
    /// A task it sent, taken back.
    CancelTask { task: String },
    /// One lifecycle action taken on another agent.
    ManageAgent { to: String, action: String, name: Option<String> },
}

/// One of a call's arguments, as a row: its name and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallRow {
    /// The argument's name; a part of one inside another is named by both ("options.depth").
    pub key: String,
    /// Its value as words: a line of it on a card, all of it in a request's detail.
    pub value: String,
    /// Its value was cut to fit the line: there is more of it.
    pub cut: bool,
}

impl ToolCall {
    /// A call to a tool of the coding tool's own, or of a server.
    pub fn new(server: Option<&str>, tool: &str, input: Value) -> ToolCall {
        let server = server.map(str::trim).filter(|s| !s.is_empty()).map(String::from);
        ToolCall { server, tool: tool.trim().to_string(), input }
    }

    /// The same call cut to what is worth keeping and sending to every radio: no text longer than
    /// [`KEPT_LONGEST`], no list or object of more than a few dozen, nothing deeper than a few levels.
    pub fn bounded(self) -> ToolCall {
        ToolCall { input: bound(self.input, 0), ..self }
    }

    /// Which of airband's own tools it is, read by its typed id (the server and the tool), with what it was
    /// given. Nothing for any other tool, or for one of ours given something it does not take.
    pub fn ours(&self) -> Option<Ours> {
        if self.server.as_deref() != Some(AIRBAND) {
            return None;
        }
        let text = |key: &str| self.input[key].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from);
        Some(match self.tool.as_str() {
            "send_to_agent" => Ours::SendToAgent { to: text("to")?, text: text("text")? },
            "start_agent" => Ours::StartAgent { computer: text("computer")?, team: text("team")?, text: text("text")? },
            "send_to_user" => Ours::SendToUser { files: self.input["files"].as_array()?.iter().filter_map(Value::as_str).map(str::trim).filter(|f| !f.is_empty()).map(String::from).collect(), caption: text("caption") },
            "get_task" => Ours::GetTask { task: text("task")? },
            "list_agents" => Ours::ListAgents,
            "move_session" => Ours::MoveSession { from: text("from")?, workspace: self.input["workspace"].as_bool() == Some(true), into: text("into") },
            "cancel_task" => Ours::CancelTask { task: text("task")? },
            "manage_agent" => Ours::ManageAgent { to: text("to")?, action: text("action")?, name: text("name") },
            _ => return None,
        })
    }

    /// What to call it at the head of its card: a server's tool by the server and the tool, as words
    /// ("airband · send to agent"); a tool of the coding tool's own by its own name, as words ("Bash").
    pub fn title(&self) -> String {
        match &self.server {
            Some(server) => format!("{} \u{b7} {}", words(server), words(&self.tool)),
            None => words(&self.tool),
        }
    }

    /// What the call does, as words that finish "wants to …": what a request for leave to make it says. All of
    /// it that he answers is in them: for one of ours, what it sends and to whom; for any other, which tool, its
    /// arguments being in its rows.
    pub fn asks(&self) -> String {
        match self.ours() {
            Some(Ours::SendToAgent { to, text }) => format!("write to {to}: {text}"),
            Some(Ours::StartAgent { computer, team, text }) => format!("start an agent in {team} on {computer}: {text}"),
            Some(Ours::SendToUser { files, caption }) => match caption {
                Some(caption) => format!("send you {}: {caption}", names(&files)),
                None => format!("send you {}", names(&files)),
            },
            Some(Ours::GetTask { task }) => format!("check on task {task}"),
            Some(Ours::ListAgents) => "list your agents".into(),
            Some(Ours::MoveSession { from, workspace, into }) => {
                let work = if workspace { " with its branch and uncommitted work" } else { "" };
                match into {
                    Some(into) => format!("move {from} to this computer{work}, into {into}"),
                    None => format!("move {from} to this computer{work}"),
                }
            }
            Some(Ours::CancelTask { task }) => format!("take back task {task}"),
            Some(Ours::ManageAgent { to, action, name }) => match name {
                Some(name) => format!("{action} {to} to {name}"),
                None => format!("{action} {to}"),
            },
            None => match self.given() {
                Some(given) => format!("use {} with {given}", self.title()),
                None => format!("use {}", self.title()),
            },
        }
    }

    /// What it was given, said shortly after what it does: its first rows, each value cut to a line ("table:
    /// orders; where.id: 1, 2"). Nothing when it was given nothing. All of it is in [`ToolCall::detail`].
    pub fn given(&self) -> Option<String> {
        let rows = self.rows();
        let mut said: Vec<String> = rows.iter().take(ROWS_FOLDED as usize).map(|r| format!("{}: {}", r.key, r.value)).collect();
        if rows.len() > ROWS_FOLDED as usize {
            said.push("\u{2026}".into());
        }
        (!said.is_empty()).then(|| said.join("; "))
    }

    /// What its card's line says it asks, in a sentence, without the question at its end: the card says the rest.
    pub fn asked(&self) -> String {
        match self.ours() {
            Some(Ours::SendToAgent { .. }) => "Wants to send this to another agent.".into(),
            Some(Ours::StartAgent { .. }) => "Wants to start an agent.".into(),
            Some(Ours::SendToUser { .. }) => "Wants to send you this.".into(),
            Some(_) => format!("Wants to {}.", self.asks()),
            None => "Wants to use this tool.".into(),
        }
    }

    /// One of ours said in a sentence on its card, for those its card shows as one: starting an agent (its
    /// first instruction goes under it), looking at or taking back a task, listing his agents, moving a session.
    /// Nothing for the others: a message is drawn as a line between agents, files as themselves, any other tool
    /// as its rows.
    pub fn sentence(&self) -> Option<String> {
        match self.ours()? {
            Ours::StartAgent { computer, team, .. } => Some(format!("Start an agent in {team} on {computer}.")),
            Ours::SendToAgent { .. } | Ours::SendToUser { .. } => None,
            _ => Some(sentence(&self.asks())),
        }
    }

    /// Its arguments as rows, in the order it was given them, each value cut to a line: what a card shows of a
    /// tool that is not one of ours.
    pub fn rows(&self) -> Vec<CallRow> {
        let mut rows = Vec::new();
        flatten(&self.input, String::new(), 0, &mut rows);
        rows.into_iter()
            .map(|(key, value)| {
                let line = value.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
                let shown = crate::prose::clip(line, ROW_LONGEST);
                let cut = shown != value;
                CallRow { key, value: shown, cut }
            })
            .collect()
    }

    /// All of it, for when he wants to see it: its title, and under it each argument with its whole value.
    pub fn detail(&self) -> String {
        let mut rows = Vec::new();
        flatten(&self.input, String::new(), 0, &mut rows);
        let mut out = self.title();
        for (key, value) in rows {
            out.push('\n');
            if value.contains('\n') {
                out.push_str(&format!("{key}:\n{value}"));
            } else {
                out.push_str(&format!("{key}: {value}"));
            }
        }
        out
    }
}

/// The question at the end of a request for leave's line while it waits.
pub const ALLOW: &str = "Allow?";

/// A name as words: its parts joined by spaces where the name joins them with `_`.
fn words(name: &str) -> String {
    name.split('_').filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Words, as a sentence: starting with a capital, ending with a stop.
fn sentence(words: &str) -> String {
    let mut chars = words.chars();
    let first = chars.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
    format!("{first}{}.", chars.as_str())
}

/// Files by their names, without the folders they are in: "a.png, notes.md and log.txt".
fn names(files: &[String]) -> String {
    let named: Vec<&str> = files.iter().map(|f| f.rsplit(['/', '\\']).next().unwrap_or(f)).collect();
    match named.as_slice() {
        [] => "files".into(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// What a call was given, cut to what is kept: see [`ToolCall::bounded`].
fn bound(value: Value, depth: usize) -> Value {
    match value {
        Value::String(s) if s.chars().count() > KEPT_LONGEST => Value::String(crate::prose::clip(&s, KEPT_LONGEST)),
        Value::Array(items) if depth >= DEEPEST => Value::String(format!("{} items", items.len())),
        Value::Object(fields) if depth >= DEEPEST => Value::String(format!("{} fields", fields.len())),
        Value::Array(items) => Value::Array(items.into_iter().take(KEPT_MOST).map(|v| bound(v, depth + 1)).collect()),
        Value::Object(fields) => Value::Object(fields.into_iter().take(KEPT_MOST).map(|(k, v)| (k, bound(v, depth + 1))).collect()),
        other => other,
    }
}

/// Each value in what a call was given, by the names that lead to it: a list of plain values as one row of
/// them, a list or object of more as a row for each part. Nothing given is no row.
fn flatten(value: &Value, key: String, depth: usize, rows: &mut Vec<(String, String)>) {
    let at = |part: &str| if key.is_empty() { part.to_string() } else { format!("{key}.{part}") };
    let plain = |v: &Value| !v.is_array() && !v.is_object();
    match value {
        Value::Null => {}
        Value::String(s) => rows.push((name_or_input(&key), s.clone())),
        Value::Bool(b) => rows.push((name_or_input(&key), if *b { "yes".into() } else { "no".into() })),
        Value::Number(n) => rows.push((name_or_input(&key), n.to_string())),
        Value::Array(items) if items.is_empty() => rows.push((name_or_input(&key), "none".into())),
        Value::Array(items) if items.iter().all(plain) => rows.push((name_or_input(&key), items.iter().map(scalar).collect::<Vec<_>>().join(", "))),
        Value::Object(_) | Value::Array(_) if depth >= DEEPEST => rows.push((name_or_input(&key), "…".into())),
        Value::Array(items) => items.iter().enumerate().for_each(|(i, v)| flatten(v, at(&(i + 1).to_string()), depth + 1, rows)),
        Value::Object(fields) => fields.iter().for_each(|(k, v)| flatten(v, at(k), depth + 1, rows)),
    }
}

/// A row's name: what was given as a whole, not under any name, is the call's input.
fn name_or_input(key: &str) -> String {
    if key.is_empty() { "input".into() } else { key.to_string() }
}

/// A plain value as words.
fn scalar(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(true) => "yes".into(),
        Value::Bool(false) => "no".into(),
        Value::Null => "none".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ours(tool: &str, input: Value) -> ToolCall {
        ToolCall::new(Some(AIRBAND), tool, input)
    }

    #[test]
    fn a_message_to_another_agent_is_known_by_its_server_and_tool_and_said_as_one() {
        let call = ours("send_to_agent", json!({ "to": "charles's Mac mini/airband three", "text": "Hi \u{2014} run the tests" }));
        assert_eq!(call.ours(), Some(Ours::SendToAgent { to: "charles's Mac mini/airband three".into(), text: "Hi \u{2014} run the tests".into() }));
        assert_eq!(call.title(), "airband \u{b7} send to agent");
        assert_eq!(call.asks(), "write to charles's Mac mini/airband three: Hi \u{2014} run the tests");
        assert_eq!((call.asked().as_str(), call.sentence()), ("Wants to send this to another agent.", None));
        // the same tool of another server is not ours, whatever it is called
        let theirs = ToolCall::new(Some("other"), "send_to_agent", call.input.clone());
        assert_eq!((theirs.ours(), theirs.asks().as_str()), (None, "use other \u{b7} send to agent with to: charles's Mac mini/airband three; text: Hi \u{2014} run the tests"));
        // one of ours not given what it takes is not said as ours
        assert_eq!(ours("send_to_agent", json!({ "to": "x" })).ours(), None);
    }

    #[test]
    fn each_of_airbands_own_tools_has_its_sentence() {
        let said = |tool: &str, input: Value| ours(tool, input).sentence();
        assert_eq!(said("start_agent", json!({ "computer": "studio", "team": "shop", "text": "go" })).as_deref(), Some("Start an agent in shop on studio."));
        assert_eq!(said("get_task", json!({ "task": "t1" })).as_deref(), Some("Check on task t1."));
        assert_eq!(said("list_agents", json!({})).as_deref(), Some("List your agents."));
        assert_eq!(said("cancel_task", json!({ "task": "t1" })).as_deref(), Some("Take back task t1."));
        assert_eq!(said("move_session", json!({ "from": "studio/shop 2", "workspace": true })).as_deref(), Some("Move studio/shop 2 to this computer with its branch and uncommitted work."));
        assert_eq!(said("send_to_user", json!({ "files": ["/x/a.png"] })), None);
        assert_eq!(ours("send_to_user", json!({ "files": ["/x/a.png", "C:\\y\\b.pdf", "c.txt"], "caption": "the build" })).asks(), "send you a.png, b.pdf and c.txt: the build");
    }

    #[test]
    fn any_other_tool_is_its_title_and_its_arguments_as_rows_each_cut_to_a_line() {
        let call = ToolCall::new(Some("claude_ai_Linear"), "create_issue", json!({ "title": "Fix it", "body": format!("first line\n{}", "x".repeat(500)), "labels": ["bug", "p1"], "options": { "draft": true, "estimate": 3 }, "nothing": null }));
        assert_eq!(call.title(), "claude ai Linear \u{b7} create issue");
        let rows = call.rows();
        let shown: Vec<(&str, &str, bool)> = rows.iter().map(|r| (r.key.as_str(), r.value.as_str(), r.cut)).collect();
        assert_eq!(shown, [("title", "Fix it", false), ("body", "first line", true), ("labels", "bug, p1", false), ("options.draft", "yes", false), ("options.estimate", "3", false)]);
        // a huge argument is cut to a line, never shown whole on the card
        let huge = ToolCall::new(Some("db"), "load", json!({ "rows": "y".repeat(100_000) }));
        assert!(huge.rows()[0].value.chars().count() <= ROW_LONGEST && huge.rows()[0].cut);
        // and is kept only so long
        assert!(huge.bounded().input["rows"].as_str().unwrap().chars().count() <= KEPT_LONGEST);
    }

    #[test]
    fn nothing_said_of_a_call_is_its_input_as_json() {
        let calls = [
            ToolCall::new(Some("db"), "drop", json!({ "table": "orders", "where": { "id": [1, 2] } })),
            ours("send_to_agent", json!({ "to": "a/b", "text": "hi" })),
            ToolCall::new(None, "Frobnicate", json!({ "path": "/w/shop/cart.rs" })),
            ToolCall::new(None, "Odd", json!(["a", { "b": 1 }])),
        ];
        for call in calls {
            for said in [call.asks(), call.asked(), call.detail(), call.title()].into_iter().chain(call.rows().into_iter().map(|r| r.value)) {
                assert!(!said.contains('{') && !said.contains("\":"), "{said}");
            }
        }
    }
}
