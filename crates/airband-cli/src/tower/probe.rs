//! Commands for trying the tower's judgement by hand, and for `airband setup` to see that its model answers.
use super::*;

/// `airband triage`: a message on standard input; prints what he would be given for it, as a line of words.
/// `airband triage --json`: one message as JSON on standard input ([`Triage`]); prints what the tower made of
/// it as JSON ([`Triaged`]), or why no model answered. For trying the judgement by hand and for the summary
/// eval (`tools/evals/`), which compares one build's prompts with another's through this.
pub(crate) fn triage(cfg: Config, args: &[String]) -> Result<(), String> {
    let json = crate::words("triage", args, &[], &["--json"])?.is_on("json");
    let mut input = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut input).map_err(|e| e.to_string())?;
    let rt = runtime()?;
    if !json {
        let item = Item { attachments: Default::default(), notice: false, full: input.trim().to_string(), kind: None, say: None, asked: None, answers: false, peer: None };
        let j = rt.block_on(prepare(&Settings::held(cfg), &item));
        println!("{}\t{}\t{}", super::store::word(&j.kind).unwrap_or_default(), j.say, j.options.iter().enumerate().map(|(i, o)| if j.recommended == Some(i as u32) { format!("[{o}]") } else { o.clone() }).collect::<Vec<_>>().join(" | "));
        return Ok(());
    }
    let asked: Triage = serde_json::from_str(&input).map_err(|e| format!("standard input is not a message as JSON: {e}"))?;
    let peer = if asked.peer { Some(PeerTurn::Between) } else { asked.after_reply.then_some(PeerTurn::AfterReply) };
    let item = Item { attachments: Default::default(), notice: false, full: asked.message.trim().to_string(), kind: None, say: None, answers: peer.is_none() && asked.answers && asked.asked.is_some(), asked: asked.asked, peer };
    let settings = Settings::held(cfg.clone());
    // no model answer is said, never stood in for by the message as written: the eval counts it as a failure
    let j = rt.block_on(judge::summarize_by(&settings, &cfg, &item)).ok_or("no model answered")?;
    let out = Triaged { kind: super::store::word(&j.kind).unwrap_or_default(), say: j.say, options: j.options, recommended: j.recommended, read: j.read, cut: j.cut, background: j.background, own_session: j.own_session };
    println!("{}", serde_json::to_string(&out).map_err(|e| e.to_string())?);
    Ok(())
}

/// One message for `airband triage --json`: what the agent wrote, the last thing he told it, if anything, whether
/// the message is the first the agent wrote since (its reply to that), and whether one agent sent it to another
/// rather than to him.
#[derive(Deserialize)]
struct Triage {
    message: String,
    #[serde(default)]
    asked: Option<String>,
    #[serde(default)]
    answers: bool,
    #[serde(default)]
    peer: bool,
    /// The agent is speaking after another agent answered its own request.
    #[serde(default)]
    after_reply: bool,
}

/// What `airband triage --json` prints: what he would be given for the message.
#[derive(Serialize)]
struct Triaged {
    kind: String,
    /// His line, which is also what he hears.
    say: String,
    /// The answers on the question card, and which the agent itself recommended.
    options: Vec<String>,
    recommended: Option<u32>,
    read: Option<String>,
    cut: bool,
    background: bool,
    own_session: bool,
}

/// Does the model that reads for the tower answer? For `airband setup`.
pub(crate) fn try_model(cfg: &Config) -> Result<String, String> {
    let rt = runtime()?;
    // a model on this computer is fetched the first time: wait through that, and say so
    let settings = Settings::held(cfg.clone());
    settings.local.listen_after(cfg.port);
    if let Some((model, server)) = judge::local_model(&cfg.summarizer) {
        println!("  Fetching the model and starting it. The first time this is a few gigabytes and takes a while.");
        if let Err(why) = settings.local.ensure(&model, &server, local::Patience::Long) {
            settings.local.stop();
            return Err(why);
        }
    }
    println!("  Asking it something…");
    let answered = rt.block_on(judge::ask_model(&settings, judge::READY.into())).map(|_| "It answers.".into());
    // a model this command started on this computer is stopped again: the tower starts its own
    settings.local.stop();
    answered
}

/// `airband progress`: the labels of an agent's steps on standard input, one to a line; prints the note he
/// would be given for them, or "none". For trying the judgement by hand.
pub(crate) fn progress(cfg: Config) -> Result<(), String> {
    let mut text = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut text).map_err(|e| e.to_string())?;
    let steps: Vec<String> = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    let rt = runtime()?;
    println!("{}", rt.block_on(async { let s = Settings::held(cfg); judge::progress(&s, &steps).await }).unwrap_or_else(|| "none".into()));
    Ok(())
}

/// The runtime each of these commands runs its one question on.
fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())
}
