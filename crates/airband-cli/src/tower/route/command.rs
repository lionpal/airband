//! Words he said aloud to one agent, read for whether they ask its tool to run one of its commands or skills
//! ("slash compact", "use the review skill on main"). A model reads them against the list the agent's tool
//! gave, by number; what it answers is a number on that list and the words he gave it, and the agent is then
//! given the command as its tool takes it (`/name what he gave it`). Typed words are never read this way: he
//! types a command as the tool takes it.
use super::*;
use judge::{Shaped, REPLY_WITH, number, object, text};

#[derive(Deserialize)]
struct Out {
    #[serde(default)]
    command: Option<usize>,
    #[serde(default)]
    arguments: String,
}

impl Shaped for Out {
    fn shape() -> Value {
        object(&[("command", number()), ("arguments", text())])
    }
}

/// How much of what a command says of itself the model reads.
const ABOUT_READ: usize = 120;

/// How long a transcript may wait for a tool command once its recipient is known.
const READ_WITHIN: std::time::Duration = std::time::Duration::from_secs(2);

/// The command his words ask this agent's tool to run, as the tool takes it; nothing when they ask none, when
/// none of its commands runs from here, or when no model could read them.
pub(super) async fn read(app: &Arc<App>, agent: &Session, words: &str) -> Option<String> {
    let id = &agent.agent.id;
    let (reading, target, words) = (app.clone(), id.clone(), words.to_owned());
    let until = tokio::time::Instant::now() + READ_WITHIN;
    within(app, id, until, async move { recognize(&reading, &target, &words, until).await }).await
}

/// Only the caller delivers the message. If the reader takes too long it can finish cleaning up
/// its process and files, but its answer cannot turn into a second delivery.
async fn within(app: &App, id: &str, until: tokio::time::Instant, reading: impl std::future::Future<Output = Option<String>> + Send + 'static) -> Option<String> {
    let guard = app.commands.reading.one_at_a_time(id).try_lock_owned().ok()?;
    let (send, answer) = tokio::sync::oneshot::channel();
    app.tasks.now("reading a spoken command", async move {
        let result = reading.await;
        drop(guard);
        let _ = send.send(result);
    });
    match tokio::time::timeout_at(until, answer).await {
        Ok(Ok(Some(command))) => {
            log(format!("{}: his words read as one of its tool's commands", short_id(id)));
            Some(command)
        }
        Err(_) => {
            log("spoken command check timed out, using the transcript");
            None
        }
        _ => None,
    }
}

async fn recognize(app: &Arc<App>, id: &str, words: &str, until: tokio::time::Instant) -> Option<String> {
    let items: Vec<airband_core::commands::Command> = commands::of(app, id).await.ok()?.items.into_iter().filter(|c| c.runs == airband_core::commands::Runs::Here).collect();
    if items.is_empty() || tokio::time::Instant::now() >= until {
        return None;
    }
    let listed = judge::numbered_lines(items.iter().map(|c| format!("/{}: {}", c.name, airband_core::prose::clip(&c.about, ABOUT_READ))));
    let prompt = format!(
        "The user said this aloud to a coding agent: \"{words}\"\n\nThe agent's tool can run these commands and skills, each listed under a number:\n{listed}\n\n\
         Does the user ask the tool to run one of them by its name? The user may say \"slash\" and the name, \"run the … command\", \
         or \"use the … skill\", and speech may write a name as words that sound like it. Work the user asks for that one of \
         them happens to fit, or a remark about one, is not a request to run it. {REPLY_WITH} {{\"command\": the number of the one the user asks to run, or null, \"arguments\": what the user gives it to work on, \
         in the user's words, without the words that name it, else \"\"}}"
    );
    let out = judge::ask_for::<Out>(&app.settings, prompt).await.ok()?;
    let chosen = judge::listed(out.command, &items)?;
    Some(format!("{}{}", airband_core::commands::typed(&chosen.name), out.arguments.trim()).trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::Instant;

    #[tokio::test(start_paused = true)]
    async fn a_slow_command_check_releases_the_transcript_and_cannot_queue_more_checks() {
        let app = crate::tower::http::tests::app("slow-spoken-command");
        let start = Instant::now();
        let (finish, wait) = tokio::sync::oneshot::channel();
        let late = async move { wait.await.ok() };
        assert_eq!(within(&app, "a", start + READ_WITHIN, late).await, None);
        assert_eq!(start.elapsed(), READ_WITHIN);
        let until = Instant::now() + READ_WITHIN;
        assert_eq!(within(&app, "a", until, async { Some("/another".into()) }).await, None);
        assert_eq!(within(&app, "b", until, async { Some("/fast".into()) }).await.as_deref(), Some("/fast"));
        finish.send(String::from("/late")).unwrap();
        let lock = app.commands.reading.one_at_a_time("a");
        drop(lock.lock().await);
        assert_eq!(within(&app, "a", until, async { Some("/next".into()) }).await.as_deref(), Some("/next"));
    }
}
