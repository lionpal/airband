//! The ways his words get to an agent, by whichever way that agent said it can be reached (`Deliver` in
//! airband-core). A new way to reach an agent is a new variant there and a new arm here. Each arm writes what
//! its variant is defined to take: `Socket` the lines its agent's tool writes (`adapters::socket`), `Command`
//! the words on standard input, and so on. A tool that takes his words in a way of its own that is none of these goes through its
//! adapter (`Deliver::Harness`). A socket whose session says what came of each message is given one of the
//! tower's own to say it on (`replies`).
use super::super::*;
use super::Boxed;

pub(in crate::tower) trait Deliverer: Sync {
    /// Get `words` to this agent. `lines` are the chat lines they are: an agent whose tool writes down the id a
    /// delivery came under has them marked read when it takes them in.
    fn deliver<'a>(&'a self, how: &'a Deliver, agent: &'a str, words: &'a str, lines: &'a [String]) -> Boxed<'a, Result<Took, String>>;
}

/// What a way to an agent says when it has taken his words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tower) enum Took {
    /// It has them.
    Has,
    /// Its tool has them under this id, and has yet to say whether it lets them in: it may hold them at his
    /// computer until he lets them in there, or turn them away ([`crate::tower::handed`]).
    Saying(String),
}

/// The real ways, from this tower.
pub(in crate::tower) struct AgentWays(pub(in crate::tower) Arc<App>);

/// How long a way other than one the tower holds has to take his words.
const TAKES_WITHIN: Duration = Duration::from_secs(30);

fn delivery_timeout(_how: &Deliver) -> Duration {
    // Before pasting, at the console and before pressing Enter, the helper
    // asks Windows which process has the conversation open.
    #[cfg(windows)]
    if let Deliver::Command { argv } = _how
        && matches!(argv.as_slice(), [_, screen, send, _, _] if screen == "screen" && send == "send-agy")
    {
        return Duration::from_secs(90);
    }
    TAKES_WITHIN
}

#[cfg(windows)]
#[test]
fn only_the_terminal_send_gets_time_for_three_owner_checks() {
    let command = |send: &str| Deliver::Command {
        argv: ["airband", "screen", send, "123", "conversation"].map(String::from).to_vec(),
    };
    assert_eq!(delivery_timeout(&command("send-agy")), Duration::from_secs(90));
    assert_eq!(delivery_timeout(&command("read")), TAKES_WITHIN);
    assert_eq!(delivery_timeout(&Deliver::Held), TAKES_WITHIN);
}

impl Deliverer for AgentWays {
    fn deliver<'a>(&'a self, how: &'a Deliver, agent: &'a str, words: &'a str, lines: &'a [String]) -> Boxed<'a, Result<Took, String>> {
        Box::pin(async move {
            let app = &self.0;
            if *how == Deliver::Held {
                // one the tower runs may have to be carried on first, which has bounds of its own, and runs as
                // its own task: cut part way, by a timeout or by whoever asked going away, its holder would go
                // on starting with nobody keeping track of it
                let (app, agent, words, lines) = (app.clone(), agent.to_string(), words.to_string(), lines.to_vec());
                return tokio::spawn(async move { held::tell(&app, &agent, &words, &lines).await }).await.map_err(|e| e.to_string())?.map(|()| Took::Has);
            }
            let within = delivery_timeout(how);
            tokio::time::timeout(within, other_way(app, how, agent, words, lines))
                .await
                .map_err(|_| format!("it did not take the message within {} seconds", within.as_secs()))?
        })
    }
}

async fn other_way(app: &Arc<App>, how: &Deliver, agent: &str, words: &str, lines: &[String]) -> Result<Took, String> {
    match how {
        Deliver::Held => Err("an agent the tower holds is told through its holder".into()),
        Deliver::Socket { path, token, replies } => {
            // what is written to it is its tool's own
            let harness = app.read().find(agent).map(|s| s.agent.harness.clone()).ok_or("it is no longer on the radio")?;
            let way = crate::adapters::socket::way(&harness).ok_or_else(|| format!("{harness} sessions take nothing on a socket"))?;
            // the session writes this id on its own record of the turn, which is how it is known read
            let receipt = receipt();
            // A session that says what came of each message is given a socket of the tower's own to say it on,
            // and is listened to before anything is written: it can say at once that it holds the message.
            // One that cannot be opened costs only that news: the message still goes.
            let answer_to = match replies {
                Some(folder) => app.replies.open(app, way, folder).await.inspect_err(|e| log(format!("the message goes without a way to hear what came of it: {e}"))).ok(),
                None => None,
            };
            if answer_to.is_some() {
                app.change().hand(&receipt, agent, (way.address)(path), lines);
            }
            if let Err(e) = inbox_write(path, &(way.lines)(token.as_deref(), &receipt, words, answer_to.as_deref())).await {
                app.change().unhand(&receipt);
                return Err(e);
            }
            app.change().receipts.insert(receipt.clone(), lines.to_vec());
            Ok(if answer_to.is_some() { Took::Saying(receipt) } else { Took::Has })
        }
        Deliver::Command { argv } => {
            let (program, args) = argv.split_first().ok_or("its delivery command is empty")?;
            let mut child = tokio::process::Command::from(airband_io::child::command(program))
                .args(args)
                .env(crate::vars::AGENT_ID, agent)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .map_err(|e| format!("cannot start {program}: {e}"))?;
            let mut stdin = child.stdin.take().ok_or("it gave no way to write to it")?;
            stdin.write_all(words.as_bytes()).await.map_err(|e| e.to_string())?;
            // The terminal helper still has to check which chat is open.
            if !matches!(args, [screen, ..] if screen == "screen") {
                peers::command_written(app, agent, lines);
            }
            drop(stdin);
            let status = child.wait().await.map_err(|e| e.to_string())?;
            #[cfg(windows)]
            if matches!(args, [screen, send, _, _] if screen == "screen" && send == "send-agy")
                && let Some((_, reason)) = crate::screen::SEND_ERRORS.iter().find(|(code, _)| Some(*code) == status.code())
            {
                return Err((*reason).into());
            }
            if status.success() { Ok(Took::Has) } else { Err(format!("{program} exited with {status}")) }
        }
        Deliver::Keys { terminal, pane } => {
            let Some(row) = airband_core::catalog::terminal(terminal) else { return Err(format!("no terminal called \"{terminal}\" is known")) };
            // a newline typed into a terminal would send the message early
            let line = words.split_whitespace().collect::<Vec<_>>().join(" ");
            for args in row.runs(pane, &line) {
                let out = tokio::process::Command::from(airband_io::child::command(&row.program)).args(&args).output().await.map_err(|e| format!("cannot run {}: {e}", row.program))?;
                // what it wrote on failing is its own, and can hold his words: he is told it failed, never its text
                if !out.status.success() {
                    return Err(format!("{} stopped with an error ({})", row.program, out.status));
                }
            }
            Ok(Took::Has)
        }
        // by the tool's own way into a session that is already open, which its adapter knows
        Deliver::Harness { name, session } => {
            let (name, session, words) = (name.clone(), session.clone(), words.to_string());
            tokio::task::spawn_blocking(move || crate::adapters::deliver(&name, &session, &words)).await.map_err(|e| e.to_string())?.map(|()| Took::Has)
        }
    }
}

/// Ways to agents that take every message and keep it, for a test to see what reached whom.
#[cfg(test)]
#[derive(Default)]
pub(in crate::tower) struct FakeWays(pub(in crate::tower) std::sync::Mutex<Vec<(String, String)>>);

#[cfg(test)]
impl Deliverer for FakeWays {
    fn deliver<'a>(&'a self, _how: &'a Deliver, agent: &'a str, words: &'a str, _lines: &'a [String]) -> Boxed<'a, Result<Took, String>> {
        Box::pin(async move {
            crate::lock::held(&self.0).push((agent.to_string(), words.to_string()));
            Ok(Took::Has)
        })
    }
}

#[cfg(unix)]
pub(in crate::tower) async fn inbox_write(socket: &str, bytes: &[u8]) -> Result<(), String> {
    let mut s = tokio::net::UnixStream::connect(socket).await.map_err(|e| format!("cannot open its inbox: {e}"))?;
    s.write_all(bytes).await.map_err(|e| e.to_string())?;
    s.shutdown().await.map_err(|e| e.to_string())
}
#[cfg(windows)]
pub(in crate::tower) async fn inbox_write(socket: &str, bytes: &[u8]) -> Result<(), String> {
    use std::os::windows::io::AsRawHandle;
    // a session's inbox there is a named pipe, which asks for its token first
    let mut s = tokio::net::windows::named_pipe::ClientOptions::new().open(socket).map_err(|e| format!("cannot open its inbox: {e}"))?;
    // his words go only to a pipe of his own account's
    if !crate::win::owned_by_me(s.as_raw_handle()) {
        return Err("its inbox is not this account's, so nothing was written to it".into());
    }
    s.write_all(bytes).await.map_err(|e| e.to_string())?;
    s.shutdown().await.map_err(|e| e.to_string())
}
