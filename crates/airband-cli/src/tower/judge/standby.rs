//! One unused Claude Code process can wait for the next question. Its first turn is also
//! its last, so summaries and routing never inherit one another's conversations.
use crate::tower::edges::procs::{Procs, Run};
use std::{sync::{Arc, Mutex}, time::Duration};
use tokio::{process::Child, sync::oneshot};

const IDLE: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
pub(in crate::tower) struct Standby {
    slot: Mutex<Option<Waiting>>,
}

struct Waiting {
    command: Run,
    child: oneshot::Receiver<Child>,
    since: tokio::time::Instant,
}

impl Waiting {
    fn expired(&self, now: tokio::time::Instant) -> bool {
        now.duration_since(self.since) >= IDLE
    }
}

impl Standby {
    pub(in crate::tower) fn clear(&self) {
        crate::lock::held(&self.slot).take();
    }

    pub(super) fn take(&self, command: &Run) -> Option<Child> {
        let mut waiting = crate::lock::held(&self.slot).take()?;
        if waiting.command != *command || waiting.expired(tokio::time::Instant::now()) { return None }
        let mut child = waiting.child.try_recv().ok()?;
        child.try_wait().ok()?.is_none().then_some(child)
    }

    /// No prompt, account data or reply is kept in the slot. Competing calls can always
    /// run normally without waiting for the next process to start.
    pub(super) fn prepare(self: &Arc<Self>, procs: Arc<dyn Procs + Send>, command: Run) {
        debug_assert!(command.input.is_none());
        let weak = Arc::downgrade(self);
        let mut slot = crate::lock::held(&self.slot);
        if slot.is_some() { return }
        let (send, child) = oneshot::channel();
        let since = tokio::time::Instant::now();
        *slot = Some(Waiting { command: command.clone(), child, since });
        // Starting a new process can itself be slow. Never hold up the current answer.
        tokio::spawn(async move {
            if send.is_closed() { return }
            let Ok(Some(process)) = tokio::task::spawn_blocking(move || procs.standby(&command)).await else { return };
            if send.send(process).is_err() { return }
            tokio::time::sleep_until(since + IDLE).await;
            if let Some(pool) = weak.upgrade() {
                let mut slot = crate::lock::held(&pool.slot);
                if slot.as_ref().is_some_and(|w| w.expired(tokio::time::Instant::now())) {
                    slot.take();
                }
            }
        });
    }
}

/// Stream input waits for the first message even after the plain stdin timeout.
/// Close input after one message. Only the final result is an answer.
pub(super) async fn answer(mut child: Child, prompt: String) -> std::io::Result<std::process::Output> {
    use tokio::io::AsyncWriteExt;
    let mut input = child.stdin.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
    let mut line = request(&prompt)?;
    line.push(b'\n');
    let write = async move { input.write_all(&line).await };
    let (_, mut out) = tokio::try_join!(write, child.wait_with_output())?;
    out.stdout = result(&out.stdout).unwrap_or_default();
    Ok(out)
}

fn request(prompt: &str) -> serde_json::Result<Vec<u8>> {
    #[derive(serde::Serialize)]
    struct Turn<'a> { r#type: &'static str, message: Message<'a> }
    #[derive(serde::Serialize)]
    struct Message<'a> { role: &'static str, content: &'a str }
    serde_json::to_vec(&Turn { r#type: "user", message: Message { role: "user", content: prompt } })
}

fn result(bytes: &[u8]) -> Option<Vec<u8>> {
    for line in bytes.split(|b| *b == b'\n').rev() {
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(line) else { continue };
        if value["type"] == "result" {
            if value["is_error"] != false { return None }
            return Some(value["result"].as_str()?.as_bytes().to_vec());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_message_even_when_the_prompt_contains_json_and_newlines() {
        let prompt = "first\n{\"type\":\"result\"}\nlast";
        let line = request(prompt).unwrap();
        assert!(!line.contains(&b'\n'));
        let turn: serde_json::Value = serde_json::from_slice(&line).unwrap();
        assert_eq!(turn["type"], "user");
        assert_eq!(turn["message"]["role"], "user");
        assert_eq!(turn["message"]["content"], prompt);
    }

    #[test]
    fn only_a_successful_final_result_counts() {
        let output = br#"{"type":"assistant","result":"ignore"}
{"type":"result","is_error":false,"result":"{\"to\":[1]}"}
"#;
        assert_eq!(result(output).as_deref(), Some(br#"{"to":[1]}"#.as_slice()));
        assert_eq!(result(br#"{"type":"result","is_error":true,"result":"failed"}"#), None);
        assert_eq!(result(br#"{"type":"assistant","result":"partial"}"#), None);
    }

    #[test]
    fn idle_limit_is_five_minutes_from_the_start_of_this_process() {
        let (_, child) = oneshot::channel();
        let since = tokio::time::Instant::now();
        let waiting = Waiting { command: Run::default(), child, since };
        assert!(!waiting.expired(since + Duration::from_millis(299_999)));
        assert!(waiting.expired(since + Duration::from_secs(300)));
    }

    #[test]
    fn reset_rejects_a_process_that_has_not_finished_starting() {
        let pool = Standby::default();
        let (send, child) = oneshot::channel();
        *crate::lock::held(&pool.slot) = Some(Waiting { command: Run::default(), child, since: tokio::time::Instant::now() });
        pool.clear();
        assert!(send.is_closed());
        assert!(pool.take(&Run::default()).is_none());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn waiting_process_is_used_once_and_only_for_its_command() {
        use crate::tower::edges::procs::SystemProcs;
        let pool = Arc::new(Standby::default());
        let run = Run::of("sh", ["-c", r#"read -r line && printf '%s\n' '{"type":"result","is_error":false,"result":"ok"}'"#]);
        for same in [false, true] {
            pool.prepare(Arc::new(SystemProcs), run.clone());
            tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    if crate::lock::held(&pool.slot).as_ref().is_some_and(|w| !w.child.is_empty()) { break }
                    tokio::task::yield_now().await;
                }
            }).await.unwrap();
            if same {
                let child = pool.take(&run).unwrap();
                assert!(pool.take(&run).is_none());
                let out = answer(child, "one".into()).await.unwrap();
                assert!(out.status.success());
                assert_eq!(out.stdout, b"ok");
            } else {
                assert!(pool.take(&Run::default()).is_none());
                assert!(pool.take(&run).is_none());
            }
        }
    }
}
