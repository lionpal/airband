//! The part of A2A 1.0 (a2a-protocol.org, checked 2026-12-03) that two of his towers use, with A2A's own field
//! names and values: a [`Message`] of [`Part`]s, a [`Task`] and its [`TaskState`], an [`AgentCard`] for each agent,
//! and the JSON-RPC 2.0 requests `SendMessage`, `GetTask`, `CancelTask` and `SubscribeToTask` with their answers.
//! Enums are written as ProtoJSON writes them (`TASK_STATE_COMPLETED`, `ROLE_USER`), as A2A 1.0 says.
//!
//! What a message says is his agents' words: the Debug form of every type that carries them says how long they
//! are, never what they say.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The JSON-RPC version every request and answer says.
pub const JSONRPC: &str = "2.0";

/// Who sent a message. A message from the asking agent is `User` in A2A; here that never means him (the
/// teammate extension, [`super::Teammate`], says who it is).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    #[serde(rename = "ROLE_USER")]
    User,
    #[serde(rename = "ROLE_AGENT")]
    Agent,
}

/// One piece of a message. A2A 1.0 has exactly one of `text`, `raw`, `url` or `data` in each; his towers send text.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

impl Part {
    pub fn text(text: impl Into<String>) -> Part {
        Part { text: Some(text.into()), ..Part::default() }
    }
}

impl std::fmt::Debug for Part {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Part").field("text", &self.text.as_deref().map(crate::redact::Withheld)).field("url", &self.url.is_some()).field("data", &self.data.is_some()).finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub message_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    pub role: Role,
    pub parts: Vec<Part>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_task_ids: Vec<String>,
}

impl Message {
    /// Its text parts, one after another.
    pub fn words(&self) -> String {
        self.parts.iter().filter_map(|p| p.text.as_deref()).collect::<Vec<_>>().join("\n")
    }
    /// What the extension under `uri` says in its metadata, read as its type: nothing when it says nothing, or
    /// what it says cannot be read as one.
    pub fn said_by<T: serde::de::DeserializeOwned>(&self, uri: &str) -> Option<T> {
        self.metadata.as_ref()?.get(uri).cloned().and_then(|v| serde_json::from_value(v).ok())
    }
    /// The extension under `uri` says this, and the message says it uses it.
    pub fn with<T: Serialize>(mut self, uri: &str, said: &T) -> Message {
        self.metadata.get_or_insert_with(Map::new).insert(uri.into(), serde_json::to_value(said).expect("an extension's metadata writes"));
        if !self.extensions.iter().any(|e| e == uri) {
            self.extensions.push(uri.into());
        }
        self
    }
}

/// Where a task stands, as A2A 1.0 names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TaskState {
    #[serde(rename = "TASK_STATE_SUBMITTED")]
    Submitted,
    #[serde(rename = "TASK_STATE_WORKING")]
    Working,
    #[serde(rename = "TASK_STATE_INPUT_REQUIRED")]
    InputRequired,
    #[serde(rename = "TASK_STATE_AUTH_REQUIRED")]
    AuthRequired,
    #[serde(rename = "TASK_STATE_COMPLETED")]
    Completed,
    #[serde(rename = "TASK_STATE_FAILED")]
    Failed,
    #[serde(rename = "TASK_STATE_CANCELED")]
    Canceled,
    #[serde(rename = "TASK_STATE_REJECTED")]
    Rejected,
}

impl TaskState {
    /// Nothing more happens to a task in this state.
    pub fn ended(self) -> bool {
        matches!(self, TaskState::Completed | TaskState::Failed | TaskState::Canceled | TaskState::Rejected)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskStatus {
    pub state: TaskState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<Message>,
    /// ISO 8601, in UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_id: Option<String>,
    pub status: TaskStatus,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<Message>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

impl Task {
    /// What the extension under `uri` says in the task's metadata, read as its type.
    pub fn said_by<T: serde::de::DeserializeOwned>(&self, uri: &str) -> Option<T> {
        self.metadata.as_ref()?.get(uri).cloned().and_then(|v| serde_json::from_value(v).ok())
    }
    pub fn with<T: Serialize>(mut self, uri: &str, said: &T) -> Task {
        self.metadata.get_or_insert_with(Map::new).insert(uri.into(), serde_json::to_value(said).expect("an extension's metadata writes"));
        self
    }
}

/// One agent, as another of his computers sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCard {
    pub name: String,
    pub description: String,
    pub supported_interfaces: Vec<AgentInterface>,
    pub version: String,
    pub capabilities: AgentCapabilities,
    pub default_input_modes: Vec<String>,
    pub default_output_modes: Vec<String>,
    pub skills: Vec<AgentSkill>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInterface {
    pub url: String,
    pub protocol_binding: String,
    pub protocol_version: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCapabilities {
    #[serde(default)]
    pub streaming: bool,
    #[serde(default)]
    pub push_notifications: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<AgentExtension>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentExtension {
    pub uri: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub tags: Vec<String>,
}

/// `SendMessage`'s params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendMessageRequest {
    pub message: Message,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

/// `GetTask`'s params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetTaskRequest {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_length: Option<u32>,
}

/// `CancelTask`'s and `SubscribeToTask`'s params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskIdRequest {
    pub id: String,
}

/// `SendMessage`'s result: the task it made (his towers always answer with one).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SendMessageResponse {
    Task(Task),
    Message(Message),
}

/// One event of `SubscribeToTask`. Over the sealed link one call is held open until the task changes, and
/// answered with the task as it then is (the binding's stand-in for a stream: [`super::BINDING`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamResponse {
    Task(Task),
}

/// A JSON-RPC request in A2A, each method with its own params: one this build does not have is not read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params")]
pub enum Call {
    SendMessage(Box<SendMessageRequest>),
    GetTask(GetTaskRequest),
    CancelTask(TaskIdRequest),
    SubscribeToTask(TaskIdRequest),
}

impl Call {
    /// The method's name, for the log.
    pub fn method(&self) -> &'static str {
        match self {
            Call::SendMessage(_) => "SendMessage",
            Call::GetTask(_) => "GetTask",
            Call::CancelTask(_) => "CancelTask",
            Call::SubscribeToTask(_) => "SubscribeToTask",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(flatten)]
    pub call: Call,
}

impl Request {
    pub fn new(id: impl Into<String>, call: Call) -> Request {
        Request { jsonrpc: JSONRPC.into(), id: Value::String(id.into()), call }
    }
}

/// What a call came to: its result, or a JSON-RPC error.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl Response {
    pub fn ok<T: Serialize>(id: Value, result: &T) -> Response {
        Response { jsonrpc: JSONRPC.into(), id, result: Some(serde_json::to_value(result).expect("a result writes")), error: None }
    }
    pub fn failed(id: Value, error: RpcError) -> Response {
        Response { jsonrpc: JSONRPC.into(), id, result: None, error: Some(error) }
    }
    /// The result, read as `T`; the error, or why the result could not be read.
    pub fn read<T: serde::de::DeserializeOwned>(self) -> Result<T, RpcError> {
        match (self.result, self.error) {
            (_, Some(e)) => Err(e),
            (Some(v), None) => serde_json::from_value(v).map_err(|e| RpcError::new(ErrorCode::Internal, e.to_string())),
            (None, None) => Err(RpcError::new(ErrorCode::Internal, "an answer with neither a result nor an error")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

/// The error codes his towers answer with: JSON-RPC's own and A2A's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    InvalidRequest,
    MethodNotFound,
    InvalidParams,
    Internal,
    TaskNotFound,
    TaskNotCancelable,
    UnsupportedOperation,
}

impl ErrorCode {
    pub fn code(self) -> i64 {
        match self {
            ErrorCode::InvalidRequest => -32600,
            ErrorCode::MethodNotFound => -32601,
            ErrorCode::InvalidParams => -32602,
            ErrorCode::Internal => -32603,
            ErrorCode::TaskNotFound => -32001,
            ErrorCode::TaskNotCancelable => -32002,
            ErrorCode::UnsupportedOperation => -32004,
        }
    }
    pub fn of(code: i64) -> Option<ErrorCode> {
        [ErrorCode::InvalidRequest, ErrorCode::MethodNotFound, ErrorCode::InvalidParams, ErrorCode::Internal, ErrorCode::TaskNotFound, ErrorCode::TaskNotCancelable, ErrorCode::UnsupportedOperation].into_iter().find(|c| c.code() == code)
    }
}

impl RpcError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> RpcError {
        RpcError { code: code.code(), message: message.into() }
    }
    pub fn kind(&self) -> Option<ErrorCode> {
        ErrorCode::of(self.code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_specs_own_shapes_read_and_write_back_the_same() {
        // A2A 1.0's SendMessage request, as its JSON-RPC binding writes one
        let sent = r#"{"jsonrpc":"2.0","id":"req-1","method":"SendMessage","params":{"message":{"messageId":"m-1","contextId":"c-1","role":"ROLE_USER","parts":[{"text":"Package 0.9.19"}],"extensions":["https://airband.dev/a2a/ext/teammate/v1"],"metadata":{"https://airband.dev/a2a/ext/teammate/v1":{"computer":"windows","agent":"a1","callsign":"airband 1","hop":1}}}}}"#;
        let read: Request = serde_json::from_str(sent).unwrap();
        let Call::SendMessage(ref p) = read.call else { panic!("read as another method") };
        assert_eq!((p.message.role, p.message.words().as_str()), (Role::User, "Package 0.9.19"));
        let teammate: super::super::Teammate = p.message.said_by(super::super::TEAMMATE).unwrap();
        assert_eq!(teammate.hop, 1);
        assert_eq!(serde_json::to_value(&read).unwrap(), serde_json::from_str::<Value>(sent).unwrap());
        // GetTask, as the spec's example has it
        let get: Request = serde_json::from_str(r#"{"jsonrpc":"2.0","id":2,"method":"GetTask","params":{"id":"task-uuid","historyLength":10}}"#).unwrap();
        assert_eq!(get.call, Call::GetTask(GetTaskRequest { id: "task-uuid".into(), history_length: Some(10) }));
        // a task, its states as ProtoJSON writes them, the result wrapped as {"task": ...}
        let task = r#"{"id":"t-1","contextId":"c-1","status":{"state":"TASK_STATE_COMPLETED","timestamp":"2026-12-03T10:00:00Z","message":{"messageId":"m-2","role":"ROLE_AGENT","parts":[{"text":"Done"}]}}}"#;
        let t: Task = serde_json::from_str(task).unwrap();
        assert!(t.status.state.ended());
        let answered = Response::ok(Value::from("req-1"), &SendMessageResponse::Task(t.clone()));
        assert_eq!(serde_json::to_value(&answered).unwrap()["result"]["task"]["status"]["state"], "TASK_STATE_COMPLETED");
        assert_eq!(answered.read::<SendMessageResponse>().unwrap(), SendMessageResponse::Task(t));
        for (state, said) in [(TaskState::Submitted, "TASK_STATE_SUBMITTED"), (TaskState::Canceled, "TASK_STATE_CANCELED"), (TaskState::AuthRequired, "TASK_STATE_AUTH_REQUIRED"), (TaskState::Rejected, "TASK_STATE_REJECTED")] {
            assert_eq!(serde_json::to_value(state).unwrap(), said);
        }
        // a method this build does not have is not read as one it has
        assert!(serde_json::from_str::<Request>(r#"{"jsonrpc":"2.0","id":3,"method":"CreateTaskPushNotificationConfig","params":{}}"#).is_err());
    }

    #[test]
    fn an_error_says_a2as_codes_and_a_message_s_words_never_reach_a_debug_form() {
        assert_eq!((ErrorCode::TaskNotFound.code(), ErrorCode::TaskNotCancelable.code(), ErrorCode::UnsupportedOperation.code()), (-32001, -32002, -32004));
        let no = Response::failed(Value::from(1), RpcError::new(ErrorCode::TaskNotFound, "no such task"));
        assert_eq!(no.read::<Task>().unwrap_err().kind(), Some(ErrorCode::TaskNotFound));
        let m = Message { message_id: "m".into(), context_id: None, task_id: None, role: Role::User, parts: vec![Part::text("the release key is in the drawer")], metadata: None, extensions: vec![], reference_task_ids: vec![] };
        assert!(!format!("{m:?}").contains("drawer"));
    }
}
