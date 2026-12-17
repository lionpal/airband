//! Asking the model that reads for the tower: by its service, a command, or a server on this computer. Which
//! one is chosen, and what came of the last time, is `chosen`'s.
#![expect(clippy::disallowed_macros, reason = "each reader service's own request bodies")]

airband_core::row_keys! {
    /// What a reader's `by` says, by name: the names the readers here read. A test holds airband's own rows
    /// for reading to these (`a_reading_row_says_only_what_the_readers_read`).
    pub(in crate::tower) enum Told {
        Model = "model",
        Server = "server",
        Cold = "cold",
        Shaped = "shaped",
        Argv = "argv",
        WithShape = "with_shape",
        Brief = "brief",
        /// The environment the program is run with.
        Env = "env",
    }
}
use super::*;

/// What a model is asked to see that it answers at all.
pub(crate) const READY: &str = "Reply with the one word: ready";
/// How long a service has to answer one question.
const SERVICE_ANSWERS_WITHIN: Duration = Duration::from_secs(60);
/// The most a model on this computer writes for one answer: what it is asked for is a short object or a few
/// sentences.
const LOCAL_ANSWER_TOKENS: u32 = 400;
/// How long a coding tool's own command has to answer one question.
const PROGRAM_ANSWERS_WITHIN: Duration = Duration::from_secs(90);

/// One question to a model behind an API key, off the async threads. `read` finds the answer in what came back.
/// One call to a service that speaks the common chat-completions interface. `auth` is the header its key goes in and the
/// value there, as its row says; a service with no key (one on his own computer) is sent none.
pub(super) async fn ask_api(url: String, auth: Option<(String, String)>, body: Value, check: Option<airband_core::providers::Check>) -> Result<String, Trouble> {
    tokio::task::spawn_blocking(move || {
        let req = airband_io::http::Ask::post(&url).headers(auth).json(&body);
        // What a service writes back when it refuses is never passed on or written down: some quote part of
        // the key they were sent. The status says enough.
        // Reuse idle connections. Each request still supplies its own key and message.
        static CLIENT: std::sync::LazyLock<airband_io::http::Client> = std::sync::LazyLock::new(|| airband_io::http::Client::new(SERVICE_ANSWERS_WITHIN));
        let mut res = CLIENT.send(req).map_err(|_| Trouble::Unreachable)?;
        let status = res.status().as_u16();
        if status != 200 {
            return Err(Trouble::of_status(status, check.as_ref()));
        }
        let v: Value = res.body_mut().read_json().map_err(|_| Trouble::NoAnswer)?;
        v["choices"][0]["message"]["content"].as_str().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).ok_or(Trouble::NoAnswer)
    })
    .await
    .map_err(|_| Trouble::Program)?
}

pub(crate) use airband_core::providers::Trouble;

/// Ask the model that reads for the tower. When it does not answer, that is the answer: he is told why on his
/// phone and gets what the agent wrote, and no other model is asked.
pub(in crate::tower) async fn ask_model(settings: &Settings, prompt: String) -> Result<String, String> {
    ask_shaped(settings, prompt, None).await
}

/// The same, for a call that wants JSON of a known shape. A service that can be held to a schema is, so its
/// answer always parses; the others are asked in words, as before.
pub(super) async fn ask_shaped(settings: &Settings, prompt: String, shape: Option<Value>) -> Result<String, String> {
    let model = settings.reader();
    let asked = ask(settings, &model, prompt, shape).await;
    // with nothing chosen there is nothing that failed
    if !model.is_none() {
        settings.asked(asked.as_ref().err().map(|failed| failed.0));
    }
    asked.map_err(|Failed(trouble, more)| if more.is_empty() { format!("{trouble:?}") } else { format!("{trouble:?} ({more})") })
}

/// The model he chose, as the tower's edge to a model ([`crate::tower::edges::models::Model`]): the settings
/// say which it is, and asking them asks it.
impl crate::tower::edges::models::Model for Settings {
    fn ask<'a>(&'a self, prompt: String, shape: Option<Value>) -> crate::tower::edges::Boxed<'a, Result<String, String>> {
        Box::pin(ask_shaped(self, prompt, shape))
    }
}

/// What comes back from asking: the model's answer, or why there is none.
pub(super) type Asked<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, Failed>> + Send + 'a>>;

/// One way of reaching a model that reads: its name in a provider's row (`by.interface`), what it can do
/// that a row may say it needs, and what a row has to tell it.
pub(crate) struct Reader {
    pub(crate) is: Interface,
    /// It starts a program on this computer. Such an offer is honoured only as it is compiled in
    /// (`airband_core::catalog::BUILT_IN_ONLY`).
    pub(crate) runs: bool,
    ask: for<'a> fn(&'a Settings, &'a Summarizer, &'a By, String, Option<Value>) -> Asked<'a>,
    /// The program it starts by name, found on the PATH, for this setting; nothing for one that starts none so.
    program: fn(&Summarizer, &By) -> Option<String>,
}

/// Every interface the tower reads through. A new one is a function here and a line of this table.
pub(crate) const READERS: &[Reader] = &[
    // The common chat-completions interface, which nearly every model service and every local model server accepts.
    // `cold` sends `temperature: 0`, which most services take and some refuse. `shaped`: the service can be
    // held to a JSON schema, so what comes back always parses.
    Reader { is: Interface { name: "chat", can: &[], told: &[] }, runs: false, ask: |_, m, by, prompt, shape| Box::pin(chat(m, by, prompt, shape)), program: |_, _| None },
    // A model the tower fetches and runs itself on this computer (`local.rs`), spoken to by the same chat
    // interface held to shape. `model` is named as the server takes it; `server` is the program that runs it.
    Reader { is: Interface { name: ON_THIS_COMPUTER, can: &[], told: &[Told::Model.name(), Told::Server.name()] }, runs: true, ask: |s, _, by, prompt, shape| Box::pin(on_this_computer(s.local.clone(), by, prompt, shape)), program: |_, _| None },
    // A program on this computer: the prompt on standard input, the answer on standard output. `argv` is the
    // usual command; `argv` in his settings replaces it. It can hand the program a brief (`{brief}`, and a
    // folder to run in that holds one), the shape of the answer as a file (`{shape}`), and his settings
    // (`{model}` and the like).
    Reader { is: Interface { name: "command", can: &["brief", "shape", "settings"], told: &[Told::Argv.name()] }, runs: true, ask: |s, m, by, prompt, shape| Box::pin(command(s, m, by, prompt, shape)), program: |m, by| command_argv(m, by).into_iter().next() },
];

pub(super) const ON_THIS_COMPUTER: &str = "on-this-computer";

/// Does this tower have the code to read through what this offer names?
pub(crate) fn reads(offer: &Offer) -> bool {
    offer.job == Job::Summary && READERS.iter().any(|r| r.is.fits(offer))
}

/// The model this setting has the tower run on this computer, and the program that runs it, when it is one
/// of those.
pub(crate) fn local_model(model: &Summarizer) -> Option<(String, String)> {
    let (_, offer) = model.offer(Job::Summary)?;
    READERS.iter().find(|r| r.is.name == ON_THIS_COMPUTER && r.is.fits(&offer)).map(|_| (offer.by.text(Told::Model).to_string(), offer.by.text(Told::Server).to_string()))
}

/// Ask one model, through whichever interface its row names, with what `settings` runs it with.
pub(super) async fn ask(settings: &Settings, model: &Summarizer, prompt: String, shape: Option<Value>) -> Result<String, Failed> {
    if model.is_none() {
        return Err(Trouble::NotSet.into());
    }
    let (_, offer) = model.offer(Job::Summary).ok_or_else(|| Failed(Trouble::NotSet, format!("this version of airband has nothing called \"{} {}\" that reads", model.kind, model.offer)))?;
    let reader = READERS.iter().find(|r| r.is.fits(&offer)).ok_or_else(|| Failed(Trouble::NotSet, format!("this version of airband cannot read through \"{}\" yet", model.kind)))?;
    // What starts a program on this computer is run only as this build has it compiled in, whatever a
    // catalogue taken since may say (taking one already refuses such a change; this is the same rule where
    // the program is started).
    if reader.runs && !airband_core::catalog::built().providers.iter().any(|p| p.id == model.kind && p.offers.iter().any(|o| o.id == offer.id && o.job == Job::Summary && o.by == offer.by)) {
        return Err(Failed(Trouble::NotSet, format!("\"{}\" would run a program this version of airband does not come with", model.kind)));
    }
    (reader.ask)(settings, model, &offer.by, prompt, shape).await
}

pub(super) async fn chat(model: &Summarizer, by: &By, prompt: String, shape: Option<Value>) -> Result<String, Failed> {
    let mut body = json!({ "model": model.get(Job::Summary, "model"), "messages": [{ "role": "user", "content": prompt }] });
    if by.flag(Told::Cold) {
        body["temperature"] = json!(0);
    }
    if let (true, Some(shape)) = (by.flag(Told::Shaped), shape) {
        body["response_format"] = shaped(shape);
    }
    let url = format!("{}/chat/completions", model.get(Job::Summary, "url").trim_end_matches('/'));
    // how this service takes a key is its row's to say; one sent no key needs nothing said
    let auth = by.key_header(&model.key).map_err(|_| Failed(Trouble::NotSet, "this version of airband was not told how that service takes its key".into()))?;
    // how its statuses read is its row's to say too
    let check = airband_core::catalog::current().providers.iter().find(|p| p.id == model.kind).and_then(|p| p.check.clone());
    Ok(ask_api(url, auth, body, check).await?)
}

pub(super) async fn on_this_computer(local: Arc<super::local::Local>, by: &By, prompt: String, shape: Option<Value>) -> Result<String, Failed> {
    let (name, server) = (by.text(Told::Model).to_string(), by.text(Told::Server).to_string());
    let url = {
        let name = name.clone();
        tokio::task::spawn_blocking(move || local.ensure(&name, &server, super::local::Patience::Moment)).await.map_err(|e| Failed(Trouble::Program, e.to_string()))?.map_err(|e| Failed(Trouble::Program, e))?
    };
    let mut body = json!({ "model": name, "messages": [{ "role": "user", "content": prompt }], "temperature": 0, "max_tokens": LOCAL_ANSWER_TOKENS });
    if let Some(shape) = shape {
        body["response_format"] = shaped(shape);
    }
    Ok(ask_api(format!("{url}/chat/completions"), None, body, None).await?)
}

/// The answer's shape, as a chat completions request asks for it.
fn shaped(shape: Value) -> Value {
    json!({ "type": "json_schema", "json_schema": { "name": "answer", "strict": true, "schema": shape } })
}

/// The command a command reader runs: `argv` in his settings, else its row's.
fn command_argv(model: &Summarizer, by: &By) -> Vec<String> {
    match model.set.get("argv").and_then(|a| a.as_array()) {
        Some(own) => own.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
        None => by.list(Told::Argv),
    }
}

/// The program the model he chose to read starts by name on this computer, when it is one that does: the first
/// word of a command reader's command. A service, or a model the tower runs from its own folder, has none.
pub(crate) fn summary_program(model: &Summarizer) -> Option<String> {
    if model.is_none() {
        return None;
    }
    let (_, offer) = model.offer(Job::Summary)?;
    let reader = READERS.iter().find(|r| r.is.fits(&offer))?;
    (reader.program)(model, &offer.by)
}

pub(super) async fn command(settings: &Settings, model: &Summarizer, by: &By, prompt: String, shape: Option<Value>) -> Result<String, Failed> {
    let program_failed = |more: String| Failed(Trouble::Program, more);
    let argv = command_argv(model, by);
    let mut shape_file: Option<std::path::PathBuf> = None;
    // `{brief}` in an argument is the file that tells a coding tool it is only rewriting a message here
    let folder = brief_folder(by).map_err(program_failed)?;
    // and `{model}`, or any other setting the row asks for, is what he set or the row's usual
    // all in one pass: a value with braces in it is never read again as a place
    let brief = folder.join("brief.md").display().to_string();
    let asked: Vec<(String, String)> = model.offer(Job::Summary).map(|(_, o)| o.asks.iter().map(|a| (a.field.clone(), model.get(Job::Summary, &a.field))).collect()).unwrap_or_default();
    let values: Vec<(&str, &str)> = std::iter::once(("brief", brief.as_str())).chain(asked.iter().map(|(n, v)| (n.as_str(), v.as_str()))).collect();
    use airband_core::template::has_place;
    // The row's arguments are read for places before anything is filled in, and filled once: what he set never
    // counts as a place. `{with_shape}` stands where the row's `with_shape` arguments go when the answer must
    // take a shape: one of them holds `{shape}`, a file with that shape. A call that wants no shape has none
    // of them.
    let mut argv = argv;
    if let Some(at) = argv.iter().position(|a| has_place(a, "with_shape")) {
        argv.splice(at..=at, if shape.is_some() { by.list(Told::WithShape) } else { Vec::new() });
    }
    match &shape {
        Some(shape) if argv.iter().any(|a| has_place(a, "shape")) => {
            let file = folder.join(format!("shape-{}.json", config::random_hex(6)));
            airband_io::files::write_atomic(&file, shape.to_string()).map_err(|e| program_failed(e.to_string()))?;
            shape_file = Some(file);
        }
        _ => argv.retain(|a| !has_place(a, "shape")),
    }
    let shape_at = shape_file.as_ref().map(|f| f.display().to_string()).unwrap_or_default();
    let values: Vec<(&str, &str)> = values.into_iter().chain(std::iter::once(("shape", shape_at.as_str()))).collect();
    let argv: Vec<String> = argv.iter().map(|a| airband_core::template::filled(a, &values)).collect();
    let (program, args) = argv.split_first().ok_or_else(|| Failed(Trouble::NotSet, "the command that reads is empty".into()))?;
    // on Windows a coding tool's command is often a .cmd shim, which only the shell can start
    let mut run = if cfg!(windows) { crate::tower::edges::procs::Run::of("cmd", [String::from("/C"), program.clone()].iter().chain(args)) } else { crate::tower::edges::procs::Run::of(program, args) };
    // run in the brief's folder: a tool that looks for an agent of its own to be finds the brief there; some
    // tools take the folder they are in from PWD, not from where they were started
    run.set = vec![("PWD".into(), folder.display().to_string()), (INTERNAL_ENV.into(), "1".into())];
    if let Some(env) = by.with.get(Told::Env.name()).and_then(Value::as_object) {
        run.set.extend(env.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))));
    }
    (run.folder, run.reads_out, run.ends_with_job) = (Some(folder.clone()), true, true);
    let claude = model.kind == "claude" && model.offer == "haiku" && !model.set.contains_key("argv");
    if claude {
        // Safe mode keeps subscription sign-in. Bare mode skips it.
        run.set.push(("CLAUDE_CODE_SAFE_MODE".into(), "1".into()));
    }
    let next = claude.then(|| run.clone());
    let ready = next.as_ref().and_then(|cmd| settings.standby.take(cmd));
    let out = tokio::time::timeout(PROGRAM_ANSWERS_WITHIN, async {
        if let Some(child) = ready {
            standby::answer(child, prompt).await
        } else {
            run.input = Some(prompt);
            settings.procs.run(run).await
        }
    }).await;
    if let Some(file) = shape_file {
        airband_io::files::remove(&file).ok();
    }
    let out = out.map_err(|_| Failed(Trouble::TooSlow, format!("{program} took over {} seconds", PROGRAM_ANSWERS_WITHIN.as_secs())))?.map_err(|e| program_failed(format!("cannot start {program}: {e}")))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || text.is_empty() {
        return Err(program_failed(format!("{program} stopped with {}", out.status)));
    }
    if let Some(cmd) = next && settings.reader().kind == "claude" {
        settings.standby.prepare(settings.procs.clone(), cmd);
    }
    Ok(text)
}
