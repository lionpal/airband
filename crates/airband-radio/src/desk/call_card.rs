//! A call an agent asks leave to make, as a host draws it: the call itself, never what it was given as JSON
//! text. airband's own tools, known by their typed id (the server "airband" and the tool), are each drawn their
//! own way: a message to another agent as a line between agents, files sent to him as themselves, the rest as
//! a sentence. Any other is its server and tool as a title, and its arguments as short rows. Every word on the
//! card is the core's (`airband_core::tool_call`).
use crate::chat::ChatWho;
use airband_core::tool_call::{Ours, ROWS_FOLDED, ToolCall};

/// A call, as its card is drawn ([`crate::ChatMessage::call`]). Drawn in place of the line's text, which says
/// the same in the tower's words for a host that does not draw this.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChatCall {
    /// The server the tool is from, when it is a server's ("airband"): with `tool`, its typed id.
    pub server: Option<String>,
    /// The tool, by its own name ("send_to_agent", "Bash").
    pub tool: String,
    /// What to call it at the card's head: "airband · send to agent", or a tool of the coding tool's own by its
    /// name.
    pub title: String,
    /// What the line says with the card: what it wants, and while it waits the question ("Wants to send this to
    /// another agent. Allow?"), or once it is over how it ended.
    pub said: String,
    /// One of airband's own tools said in a sentence: "Start an agent in shop on studio." Nothing for the others.
    pub sentence: Option<String>,
    /// A message to another agent: the agent it is written to, drawn after the line's writer the way a line
    /// between agents draws its reader. Nothing for any other call.
    pub reader: Option<ChatWho>,
    /// The words it carries, whole, as Markdown: the message to the other agent, the new agent's first
    /// instruction, or the caption of the files it sends him. Nothing when it carries none.
    pub text: Option<String>,
    /// The files it sends him, each by its name without its folder.
    pub files: Vec<String>,
    /// Its arguments, for a tool that is not one of airband's own: each a key and its value cut to a line.
    pub rows: Vec<ChatCallRow>,
    /// How many of `rows` show before the card folds: past it, the rest are a tap away.
    pub folded: u32,
}

/// One argument of a call, on its card.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChatCallRow {
    /// The argument's name ("table", or "options.depth" for one inside another).
    pub key: String,
    /// Its value as words, cut to a line.
    pub value: String,
    /// The value was cut: there is more of it, which the line's whole detail has.
    pub cut: bool,
}

impl ChatCall {
    /// A call's card, with what its line says (`said`).
    pub(crate) fn of(call: ToolCall, said: String) -> ChatCall {
        let (mut reader, mut text, mut files, mut rows) = (None, None, Vec::new(), Vec::new());
        match call.ours() {
            Some(Ours::SendToAgent { to, text: words }) => (reader, text) = (Some(ChatWho { name: to, ..ChatWho::default() }), Some(words)),
            Some(Ours::StartAgent { text: words, .. }) => text = Some(words),
            Some(Ours::SendToUser { files: sent, caption }) => (files, text) = (sent.iter().map(|f| f.rsplit(['/', '\\']).next().unwrap_or(f).to_string()).collect(), caption),
            Some(_) => {}
            None => rows = call.rows().into_iter().map(|r| ChatCallRow { key: r.key, value: r.value, cut: r.cut }).collect(),
        }
        ChatCall { title: call.title(), sentence: call.sentence(), server: call.server, tool: call.tool, said, reader, text, files, rows, folded: ROWS_FOLDED }
    }

    /// The card of a request for leave to make the call that still waits on him.
    pub(crate) fn waiting(call: ToolCall) -> ChatCall {
        let said = format!("{} {}", call.asked(), airband_core::tool_call::ALLOW);
        ChatCall::of(call, said)
    }
}

/// The card a call to a tool would be drawn as while its request waits on him: the tool by its server (none for
/// a tool of the coding tool's own) and name, and what it was given as JSON. For a host's own samples and
/// checks; the chat's lines carry their cards already. Nothing when `input` is not JSON.
#[uniffi::export]
pub fn call_card(server: Option<String>, tool: String, input: String) -> Option<ChatCall> {
    let input = serde_json::from_str(&input).ok()?;
    Some(ChatCall::waiting(ToolCall::new(server.as_deref(), &tool, input).bounded()))
}
