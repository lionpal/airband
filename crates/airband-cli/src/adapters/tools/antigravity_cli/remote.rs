//! A Remote Control conversation can belong to a CLI hosting several chats.
//! Never type into that CLI. Load just the requested conversation over ACP,
//! without creating a session or taking over the user's terminal.
#![expect(clippy::disallowed_macros, reason = "speaks the Agent Client Protocol")]
use super::*;
use airband_io::files;
use serde_json::json;
use std::{process::Stdio, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::time::timeout;

pub(crate) fn candidate(agent: &Agent) -> bool {
    agent.harness == NAME && agent.pid.is_none() && agent.deliver.is_none()
        && conversation_id(&agent.id) && agent.cwd.as_deref().is_some_and(|s| Path::new(s).is_absolute())
}

pub(crate) const UNAVAILABLE: &str = "the conversation could not be verified";
pub(crate) const BUSY: &str = "the conversation is in use";
const CLOSED: &str = "the agent closed its connection";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    Ready,
    Busy,
    Unavailable,
}

/// Refuse missing, ambiguous and stale records. A hook alone is not authority
/// to run in a folder, nor is a title a way to identify the conversation.
fn verify(root: &Path, agent: &Agent) -> Result<()> {
    use rusqlite::{Connection, OpenFlags};
    if !candidate(agent) { return Err(UNAVAILABLE) }
    let id = &agent.id;
    let at = |key| root.join(crate::adapters::row_says(NAME, key));
    let presence = at(Row::Presence);
    if crate::adapters::row_says(NAME, Row::PresenceLock) != SYSTEM_LOCK || !presence.is_dir() || !at(Row::Conversations).join(format!("{id}.db")).is_file() { return Err(UNAVAILABLE) }
    if files::locked(&presence.join(format!("{id}.lock"))).map_err(|_| UNAVAILABLE)?.unwrap_or(false) { return Err(BUSY) }
    let db = Connection::open_with_flags(at(Row::Summaries), OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|_| UNAVAILABLE)?;
    db.busy_timeout(Duration::ZERO).map_err(|_| UNAVAILABLE)?;
    let (uris, idle): (String, bool) = db.query_row(
        "SELECT workspace_uris, status = 'CASCADE_RUN_STATUS_IDLE' AND NOT not_fully_idle
         FROM conversation_summaries WHERE conversation_id = ?1 AND NOT killed
         AND COALESCE(parent_conversation_id, '') = ''",
        [id], |r| Ok((r.get(0)?, r.get(1)?))
    ).map_err(|_| UNAVAILABLE)?;
    if !idle { return Err(BUSY) }
    let folders = serde_json::from_str::<Vec<String>>(&uris).map_err(|_| UNAVAILABLE)?;
    let [uri] = folders.as_slice() else { return Err(UNAVAILABLE) };
    let folder = crate::adapters::file_path(uri).ok_or(UNAVAILABLE)?;
    let cwd = Path::new(agent.cwd.as_deref().ok_or(UNAVAILABLE)?);
    if !cwd.is_dir() || !Path::new(&folder).is_absolute() || files::real_path(cwd).map_err(|_| UNAVAILABLE)? != files::real_path(Path::new(&folder)).map_err(|_| UNAVAILABLE)? {
        return Err(UNAVAILABLE);
    }
    Ok(())
}

pub(crate) async fn status(agent: &Agent) -> Status {
    let root = state();
    let agent = agent.clone();
    match tokio::task::spawn_blocking(move || verify(&root, &agent)).await {
        Ok(Ok(())) => Status::Ready,
        Ok(Err(BUSY)) => Status::Busy,
        _ => Status::Unavailable,
    }
}

pub(crate) async fn available(agent: &Agent) -> bool {
    status(agent).await == Status::Ready
}

struct Client<R, W> {
    lines: Lines<BufReader<R>>,
    input: W,
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> Client<R, W> {
    async fn write(&mut self, v: Value) -> Result<()> {
        let mut bytes = v.to_string().into_bytes();
        bytes.push(b'\n');
        self.input.write_all(&bytes).await.map_err(|_| CLOSED)
    }

    async fn next(&mut self) -> Result<Value> {
        let line = self.lines.next_line().await.map_err(|_| CLOSED)?.ok_or(CLOSED)?;
        serde_json::from_str(&line).map_err(|_| CLOSED)
    }

    async fn call(&mut self, id: u8, method: &str, params: Value) -> Result<Value> {
        self.write(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})).await?;
        loop {
            let msg = self.next().await?;
            // History replayed during load is never the answer to this message.
            if msg["id"].is_null() { continue }
            if msg.get("method").is_some() || msg["id"] != id || !msg["result"].is_object() || msg.get("error").is_some() {
                return Err("the agent could not load this conversation");
            }
            return Ok(msg["result"].clone());
        }
    }

    async fn load(&mut self, agent: &Agent) -> Result<()> {
        let about = self.call(1, "initialize", json!({"protocolVersion":1,"clientCapabilities":{}})).await?;
        if about["agentCapabilities"]["loadSession"] != true { return Err("the agent cannot load an existing conversation") }
        let loaded = self.call(2, "session/load", json!({"sessionId":agent.id,"cwd":agent.cwd,"mcpServers":[]})).await?;
        if loaded.get("sessionId").is_some_and(|id| *id != agent.id) { return Err(UNAVAILABLE) }
        Ok(())
    }

    async fn prompt(&mut self, agent: &Agent, text: &str) -> Result<String> {
        self.write(json!({"jsonrpc":"2.0","id":3,"method":"session/prompt","params":{"sessionId":agent.id,"prompt":[{"type":"text","text":text}]}})).await?;
        let mut answer = String::new();
        loop {
            let msg = self.next().await?;
            let params = &msg["params"];
            match msg["method"].as_str() {
                Some("session/update") if params["sessionId"] == agent.id => {
                    let update = &params["update"];
                    match update["sessionUpdate"].as_str() {
                        Some("agent_message_chunk") if update["content"]["type"] == "text" => {
                            answer.push_str(update["content"]["text"].as_str().unwrap_or_default());
                        }
                        Some("tool_call") => answer.clear(),
                        _ => {}
                    }
                }
                Some("session/request_permission") if !msg["id"].is_null() && params["sessionId"] == agent.id => {
                    let (params, id, me) = (params.clone(), msg["id"].clone(), agent.clone());
                    let response = tokio::task::spawn_blocking(move || crate::acp::permission_reply(params, id, me)).await.map_err(|_| CLOSED)?;
                    self.write(response).await?;
                }
                Some(_) if !msg["id"].is_null() => {
                    self.write(json!({"jsonrpc":"2.0","id":msg["id"],"error":{"code":-32601,"message":"unsupported request"}})).await?;
                }
                None if msg["id"] == 3 => {
                    if msg["result"]["stopReason"] != "end_turn" || msg.get("error").is_some() {
                        return Err("the agent did not finish its turn");
                    }
                    return Ok(answer);
                }
                _ => {}
            }
        }
    }
}

/// Discovery must not treat the temporary client's presence as a new
/// terminal and sign off the original conversation when the client exits.
static CLIENTS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub(super) fn serving(id: &str) -> bool {
    crate::lock::held(&CLIENTS).iter().any(|entry| entry == id)
}

struct Guard(String);
impl Drop for Guard {
    fn drop(&mut self) {
        crate::lock::held(&CLIENTS).retain(|id| id != &self.0);
    }
}

pub(crate) struct Loaded {
    client: Client<tokio::process::ChildStdout, tokio::process::ChildStdin>,
    child: tokio::process::Child,
    agent: Agent,
    _guard: Guard,
}

pub(crate) async fn load(agent: Agent) -> Result<Loaded> {
    match status(&agent).await {
        Status::Ready => {}
        Status::Busy => return Err(BUSY),
        Status::Unavailable => return Err(UNAVAILABLE),
    }
    let guard = {
        let mut clients = crate::lock::held(&CLIENTS);
        if clients.contains(&agent.id) { return Err(BUSY) }
        clients.push(agent.id.clone());
        Guard(agent.id.clone())
    };
    let program = crate::adapters::row_says(NAME, airband_core::catalog::ToolKey::Program);
    let mut child = tokio::process::Command::from(airband_io::child::command(program))
        .arg("acp").current_dir(agent.cwd.as_deref().ok_or(UNAVAILABLE)?)
        .env(crate::vars::INTERNAL, "1").env(crate::vars::AGENT_ID, &agent.id)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true)
        .spawn().map_err(|_| "could not connect to the conversation")?;
    let mut client = Client {
        input: child.stdin.take().ok_or(CLOSED)?,
        lines: BufReader::new(child.stdout.take().ok_or(CLOSED)?).lines(),
    };
    timeout(Duration::from_secs(90), client.load(&agent)).await.map_err(|_| "the agent did not open the conversation in time")??;
    Ok(Loaded { client, child, agent, _guard: guard })
}

impl Loaded {
    pub(crate) async fn prompt(mut self, text: &str) -> Result<String> {
        let result = timeout(Duration::from_secs(3600), self.client.prompt(&self.agent, text)).await;
        drop(self.client);
        if timeout(Duration::from_secs(3), self.child.wait()).await.is_err() {
            self.child.kill().await.ok();
        }
        result.map_err(|_| "the agent did not finish its turn in time")?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> Agent {
        Agent { cwd: Some(crate::config::home().to_string_lossy().into_owned()), ..crate::adapters::agent_with(airband_core::encode::uuid_v4(), NAME) }
    }

    #[test]
    fn only_an_idle_root_conversation_in_its_recorded_workspace_without_a_terminal_is_available() {
        let mut agent = target();
        let root = crate::config::home().join(&agent.id);
        let dir = root.join("presence");
        files::make_folder(&dir).unwrap();
        files::make_folder(&root.join("conversations")).unwrap();
        let saved = rusqlite::Connection::open(root.join("conversations").join(format!("{}.db", agent.id))).unwrap();
        let db = rusqlite::Connection::open(root.join("conversation_summaries.db")).unwrap();
        db.execute_batch("CREATE TABLE conversation_summaries(conversation_id TEXT PRIMARY KEY, workspace_uris TEXT, parent_conversation_id TEXT, status TEXT, killed INTEGER, not_fully_idle INTEGER)").unwrap();
        let folder = agent.cwd.as_ref().unwrap().replace('\\', "/");
        let uri = format!("file:///{}", folder.trim_start_matches('/'));
        db.execute("INSERT INTO conversation_summaries VALUES (?1, ?2, '', 'CASCADE_RUN_STATUS_IDLE', 0, 0)", [&agent.id, &json!([uri]).to_string()]).unwrap();
        assert_eq!(verify(&root, &agent), Ok(()));
        let lock = files::lock(&dir.join(format!("{}.lock", agent.id))).unwrap();
        assert_eq!(verify(&root, &agent), Err(BUSY));
        drop(lock);
        db.execute_batch("UPDATE conversation_summaries SET not_fully_idle=1").unwrap();
        assert_eq!(verify(&root, &agent), Err(BUSY));
        db.execute_batch("UPDATE conversation_summaries SET not_fully_idle=0, parent_conversation_id='parent'").unwrap();
        assert_eq!(verify(&root, &agent), Err(UNAVAILABLE));
        db.execute_batch("UPDATE conversation_summaries SET parent_conversation_id=NULL").unwrap();
        agent.cwd = Some(dir.to_string_lossy().into_owned());
        assert_eq!(verify(&root, &agent), Err(UNAVAILABLE));
        agent.id = "../other".into();
        assert!(!candidate(&agent));
        drop(db);
        drop(saved);
        files::remove_folder(&root).unwrap();
    }

    fn exchange(events: Vec<Value>) -> Client<std::io::Cursor<Vec<u8>>, Vec<u8>> {
        let mut data = Vec::new();
        for event in events {
            data.extend_from_slice(event.to_string().as_bytes());
            data.push(b'\n');
        }
        Client { lines: BufReader::new(std::io::Cursor::new(data)).lines(), input: Vec::new() }
    }

    #[tokio::test]
    async fn one_prompt_by_id_ignores_history_and_other_conversations() {
        let a = target();
        let text = |id: &str, t: &str| json!({"method":"session/update","params":{"sessionId":id,"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":t}}}});
        let mut client = exchange(vec![
            json!({"id":1,"result":{"agentCapabilities":{"loadSession":true}}}),
            text(&a.id,"history"),
            json!({"id":2,"result":{}}),
            text(&a.id,"checking"),
            json!({"method":"session/update","params":{"sessionId":a.id,"update":{"sessionUpdate":"tool_call"}}}),
            text("other","unrelated answer"),
            text(&a.id,"all "),
            text(&a.id,"done"),
            json!({"id":3,"result":{"stopReason":"end_turn"}}),
        ]);
        client.load(&a).await.unwrap();
        assert_eq!(client.prompt(&a,"hello\nthere").await.unwrap(), "all done");
        let sent: Vec<Value> = std::str::from_utf8(&client.input).unwrap().lines().map(|s| serde_json::from_str(s).unwrap()).collect();
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[1]["method"], "session/load");
        assert_eq!(sent[1]["params"]["sessionId"], a.id);
        assert_eq!(sent[2]["method"], "session/prompt");
        assert_eq!(sent[2]["params"]["sessionId"], a.id);
        assert_eq!(sent[2]["params"]["prompt"][0]["text"], "hello\nthere");
    }

    #[tokio::test]
    async fn a_load_failure_cannot_start_a_fresh_conversation() {
        for response in [json!({"id":2,"error":{"code":-1}}), json!({"id":2,"result":{"sessionId":"somebody else"}})] {
            let mut client = exchange(vec![json!({"id":1,"result":{"agentCapabilities":{"loadSession":true}}}), response]);
            assert!(client.load(&target()).await.is_err());
            assert_eq!(std::str::from_utf8(&client.input).unwrap().lines().count(), 2);
        }
    }
}
