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

/// The command his words ask this agent's tool to run, as the tool takes it; nothing when they ask none, when
/// none of its commands runs from here, or when no model could read them.
pub(super) async fn read(app: &Arc<App>, agent: &Session, words: &str) -> Option<String> {
    let items: Vec<airband_core::commands::Command> = commands::of(app, &agent.agent.id).await.ok()?.items.into_iter().filter(|c| c.runs == airband_core::commands::Runs::Here).collect();
    if items.is_empty() {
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
    log(format!("{}: his words read as one of its tool's commands", short_id(&agent.agent.id)));
    Some(format!("{}{}", airband_core::commands::typed(&chosen.name), out.arguments.trim()).trim_end().to_string())
}
