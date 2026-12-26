//! The first half of the dispatcher: how much of his attention a message deserves, and what to tell him of it.
//! Also the fuller version, for "say more". The model is the one chosen to read (`models`).
#![cfg_attr(test, expect(clippy::disallowed_macros, reason = "the shapes its tests check"))]
use super::*;
use crate::providers::{By, Interface, Job, Offer};
use super::edges::models::Model;

mod asked;
pub(in crate::tower) mod batch;
mod brief;
#[cfg(test)]
mod eval;
#[cfg(test)]
mod neutral;
mod chosen;
mod later;
mod models;
pub(in crate::tower) mod standby;
pub(in crate::tower) use asked::*;
use brief::*;
pub(in crate::tower) use later::{JUDGE_NOW, judge_for_request, judge_later, judge_marked};
pub(in crate::tower) use chosen::*;
pub(crate) use models::*;

/// How much of a message a model reads, from its end: an agent ends with what it found and what it asks.
const MESSAGE_READ: usize = 12_000;
/// How much of what he last told an agent a model is shown beside its report, from its end.
const ASKED_READ: usize = 2000;
/// How much of his answer to a request for leave a model reads, from its end.
const ANSWER_READ: usize = 1000;
/// How many answers he can give with one tap, and how long each may be to fit on its button.
const OPTIONS: usize = 3;
const OPTION_LONGEST: usize = 24;
/// How long the name of what there is to read may be: a few words.
const READ_LONGEST: usize = 32;
/// A line of progress this long is not the one sentence asked for, and is not passed on.
const PROGRESS_LONGEST: usize = 400;
/// How much of a message he is given in its place when no model gives the fuller version.
const DETAIL_INSTEAD: usize = 900;

/// A model that did not answer: why, and anything more for this computer's own log. The second part is never
/// sent to a phone.
pub(crate) struct Failed(pub Trouble, pub String);

impl From<Trouble> for Failed {
    fn from(trouble: Trouble) -> Failed {
        Failed(trouble, String::new())
    }
}

/// What a model wrote, read as JSON of one shape: the one place a model's answer is read. A service held to a
/// schema answers with the JSON alone. One asked in words may wrap it in a code fence or a sentence: the object
/// is taken from its first `{` to its last `}` and read whole. Nothing when there is no such object, or it is
/// not of this shape; the caller says so.
pub(super) fn json_of<T: serde::de::DeserializeOwned>(out: &str) -> Option<T> {
    let out = out.trim();
    let object = out.find('{').zip(out.rfind('}')).filter(|(a, b)| a < b).map(|(a, b)| &out[a..=b])?;
    serde_json::from_str(object).ok()
}

/// Ask the model and read its answer as JSON of one shape. What was asked and what came back hold his words, and
/// are never logged, in any build. Err says why there is no answer.
async fn ask_json<T: serde::de::DeserializeOwned>(model: &dyn Model, prompt: String, shape: Option<Value>) -> Result<T, String> {
    json_of(&model.ask(prompt, shape).await?).ok_or_else(|| "the answer was not JSON of the shape asked for".to_string())
}

/// What a list holds under the number a model answered with. The lists it is shown are numbered from one.
pub(super) fn listed<T>(n: Option<usize>, list: &[T]) -> Option<&T> {
    list.get(n?.checked_sub(1)?)
}

/// What the judge decided about one message.
pub(super) struct Judged {
    /// The short line leaves out words or formatting available in the original.
    pub(crate) cut: bool,
    pub(crate) kind: Kind,
    pub(crate) say: String,
    /// Answers he could give with one tap.
    pub(crate) options: Vec<String>,
    /// Which of them the agent itself recommended, if it said.
    pub(crate) recommended: Option<u32>,
    /// What the message holds that he should be able to read whole, in two or three words, if anything.
    pub(crate) read: Option<String>,
    /// It stopped only to wait for work of its own that is still running: it is still at work.
    pub(crate) background: bool,
    /// Show the original from the start. Never true of a message no model read.
    pub(crate) whole: bool,
    /// The agent says it will take this answer only from him in its own session, and not from a message that
    /// reaches it another way: an answer sent from a radio to an agent the tower does not run would not count.
    pub(crate) own_session: bool,
}

/// A local Markdown picture was meant to be shown, but the line has no still image.
/// Keep the agent's words available without letting a summary claim the picture arrived.
fn missing_image(item: &Item) -> bool {
    !item.notice && item.peer != Some(PeerTurn::Between) && item.attachments.images == 0
        && item.full.contains('!')
        && airband_core::prose::images(&item.full).iter().any(|path| {
            !path.is_empty()
                && !path.starts_with("//")
                && ((path.len() >= 7 && path[..7].eq_ignore_ascii_case("file://")) || std::path::Path::new(path).is_absolute() || !path.contains(':'))
        })
}

impl Judged {
    fn with_attachment_status(mut self, item: &Item) -> Self {
        if missing_image(item) {
            self.say = format!("No image attached to this message. {}", opening(&item.full)).trim_end().to_owned();
            self.cut = true;
            self.whole = false;
            if item.peer.is_none() && self.kind == Kind::Fyi {
                self.kind = Kind::Report;
            }
        }
        self
    }

    /// The message as its agent wrote it, of this kind, with nothing read into it.
    fn as_written(item: &Item, kind: Kind) -> Judged {
        // its line is its words on one line: there is more to it whenever that leaves out how it was laid out
        Judged { kind, say: spoken(&item.full), cut: !airband_core::prose::plain_is_whole(&item.full), options: Vec::new(), recommended: None, read: None, background: false, own_session: false, whole: false }
    }
    /// The message as written, read by no model: no model answered (or has yet to). Nothing is guessed from
    /// the words: it is marked as read by no model unless its harness said what it is.
    pub(super) fn unread(item: &Item) -> Judged {
        // a message between agents was recorded as a note, which says nothing of whether a model read it
        let kind = if item.peer.is_some() { Kind::Unjudged } else { item.kind.unwrap_or(Kind::Unjudged) };
        Judged::as_written(item, kind).with_attachment_status(item)
    }
}

/// The tower's main job: decide how much of his attention a message deserves, what to tell him of it, and, when
/// it is a question he can answer by picking, what the picks are.
pub(super) async fn prepare(settings: &Settings, item: &Item) -> Judged {
    prepare_by(settings, &settings.current(), item).await
}

/// The same, asking `model`, with these settings.
async fn prepare_by(model: &dyn Model, cfg: &Config, item: &Item) -> Judged {
    summarize_by(model, cfg, item).await.unwrap_or_else(|| Judged::unread(item))
}

/// What the model made of a message, asking `model` with these settings; a harness's notice is its own words.
/// Nothing when no model answered (said in the log): then he gets the message as written ([`Judged::unread`]).
pub(super) async fn summarize_by(model: &dyn Model, cfg: &Config, item: &Item) -> Option<Judged> {
    if item.notice {
        return Some(Judged::as_written(item, Kind::NeedsYou));
    }
    // An agent can send files without words. There is nothing for a model to summarize.
    if item.full.trim().is_empty() {
        return Some(Judged::as_written(item, item.kind.unwrap_or(Kind::Unjudged)));
    }
    let parsed = ask_for::<Answer>(model, reading(cfg, item)).await;
    match parsed {
        // a kind the model made up does not read, and is no verdict: he gets the message as written
        Ok(o) if !o.say.trim().is_empty() => Some(judged(item, o)),
        other => {
            if let Err(e) = other {
                log(format!("no summary, giving the message as written: {e}"));
            }
            None
        }
    }
}

/// What a model that read a message may call it: every kind but [`Kind::Unjudged`], which says no model read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Verdict {
    #[serde(rename = "needs-you")]
    NeedsYou,
    #[serde(rename = "report")]
    Report,
    #[serde(rename = "stalled")]
    Stalled,
    #[serde(rename = "fyi")]
    Fyi,
}

impl Verdict {
    /// Every one, in the order the model is told of them.
    const ALL: [Verdict; 4] = [Verdict::NeedsYou, Verdict::Report, Verdict::Stalled, Verdict::Fyi];
    fn kind(self) -> Kind {
        match self {
            Verdict::NeedsYou => Kind::NeedsYou,
            Verdict::Report => Kind::Report,
            Verdict::Stalled => Kind::Stalled,
            Verdict::Fyi => Kind::Fyi,
        }
    }
    /// Each as the model writes it.
    fn words() -> Vec<String> {
        Verdict::ALL.iter().filter_map(airband_core::encode::word).collect()
    }
}

/// What the model reading a message for him answers.
#[derive(Deserialize)]
struct Answer {
    kind: Verdict,
    say: String,
    #[serde(default)]
    options: Vec<String>,
    #[serde(default)]
    recommended: Option<u32>,
    #[serde(default)]
    read: Option<String>,
    #[serde(default)]
    background: bool,
    #[serde(default)]
    answer_in: AnswerIn,
    #[serde(default)]
    as_written: bool,
}

/// Where the model that read a message says the user's answer has to be given. The agent that wrote it is the one
/// his answer goes to: a question it passes on from another agent, which that agent takes only in its own session,
/// is still one this agent takes from his phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
enum AnswerIn {
    /// Anywhere: a message from his phone reaches the agent that wrote this, and counts.
    #[default]
    #[serde(rename = "here")]
    Here,
    /// The agent that wrote this says it takes the answer only from him in its own session or terminal.
    #[serde(rename = "its-own-session")]
    ItsOwnSession,
    /// It passes on what another agent or session waits for, which only that one can be given: this agent still
    /// takes his answer from the phone, so it is [`AnswerIn::Here`] for him.
    #[serde(rename = "another-agent")]
    AnotherAgent,
}

impl AnswerIn {
    /// Every one, in the order the model is told of them.
    const ALL: [AnswerIn; 3] = [AnswerIn::Here, AnswerIn::ItsOwnSession, AnswerIn::AnotherAgent];
    /// Each as the model writes it.
    fn words() -> Vec<String> {
        AnswerIn::ALL.iter().filter_map(airband_core::encode::word).collect()
    }
}

impl Shaped for Answer {
    /// The words come before the verdict: a small model that has just written what the message says judges it
    /// better than one that judges first.
    fn shape() -> Value {
        object(&[
            ("say", text()),
            ("kind", one_of(&Verdict::words())),
            ("options", texts(OPTIONS)),
            ("recommended", number()),
            ("read", words_or_null()),
            ("background", flag()),
            ("answer_in", one_of(&AnswerIn::words())),
            ("as_written", flag()),
        ])
    }
}

/// The question put to the model that reads what an agent wrote when it stopped: how much it deserves his
/// attention, what to tell him, the choices he could answer with, and what to offer him to read whole.
fn reading(cfg: &Config, item: &Item) -> String {
    format!("{}\n\n{REPLY_WITH} {}\n\n{}", reading_rules(cfg), answer_format(), message_for_reading(item))
}

fn reading_rules(cfg: &Config) -> String {
    format!(
        "The user runs several coding agents at once and is often away from the computer. You are the user's \
         dispatcher: you decide what reaches the user and in how few words. Below is what one agent wrote when it \
         stopped.\n\n\
         First, \"kind\": how much of the user's attention it deserves.\n\
         - \"needs-you\": the agent has stopped and will not go on by itself: it is waiting for the user's answer \
         or for something only the user can do, or it was halted (a usage limit, an error, a missing login). Also \
         when something broke, was lost or went wrong that the user has to know now. It is a question to the user \
         or a stop, never a report that happens to mention something the user will have to do elsewhere, later \
         (pay a bill, create an account, try the new build): an agent that has answered and gone on, or finished, \
         is not waiting, and that is a \"report\" however much is left for the user to do. Nor is an agent \
         waiting on something other than the user (its own tests, a build, another agent, a service): that is not \
         \"needs-you\" however the agent words it.\n\
         - \"report\": it finished a piece of work, or found or decided something the user would want to know: a \
         result, a choice the user might disagree with, something it left undone. A concrete result for the user \
         still counts when it starts with an acknowledgement or other work continues.\n\
         - \"stalled\": it has stopped part way. It says what it will do next (\"Next I will…\", \"I'll now…\"), \
         or that it is starting or carrying on, but this is where it stopped: the work is not finished and it \
         asks the user nothing. Remember that it wrote this as it stopped, so nothing it says it is about to do is being done. \
         It needs a nudge to go on, not an answer. The exception is an agent waiting for something that will \
         bring it back by itself (a build, a test run, a background task): that is \"fyi\".\n\
         - \"fyi\": the user would not miss it. A message whose whole content is that there is nothing to tell \
         (\"nothing new\", \"no change since last check\", \"still waiting\") is always this, never \"stalled\" \
         or \"report\": an agent that checks on a timer and found nothing has not stopped short of anything. \
         Also: progress chatter, an acknowledgement (\"OK, starting\"), a plan it is about to carry out anyway, a \
         restatement of what the user just told it, an interim note while work goes on. A message that only \
         acknowledges what the user asked and says it is starting on it (\"Got it, starting on the copy now\") is \
         \"fyi\", never \"stalled\": nothing was left part way.\n\
         When unsure between two, pick the lower one, unless the agent is waiting on the user or has stopped with \
         work it said it would still do: a message that ends by saying what comes next (\"next up is the \
         importer\", \"then I will wire the tests\") from an agent that has stopped is \"stalled\", however much \
         it reports before that.\n\n\
         Then \"say\": what to tell the user.\n\
         {how}\n\n\
         Then the other fields.\n\
         \"options\", only when it is \"needs-you\": the choices, as button labels, for the question the agent \
         ends on (its actual ask, usually its last sentence). At most three, one to three words each, in the \
         order the agent gave them. A question the user can answer with a yes or a no (\"Should I…?\", \"Shall \
         I…?\", \"Want me to…?\", \"Do you want me to…?\") always gets [\"Yes\",\"No\"], however much the message \
         says before it. \"Rewrite them or leave them?\" gets [\"Rewrite\",\"Leave\"]. Other decisions the \
         message lists or leaves open for later never take the buttons away from the question it ends on: they \
         go in \"say\". Give none only when that question needs the user's own words (wording, names, a number, \
         a choice among things it did not name), or when what it waits for is something the user has to go and \
         do.\n\
         \"recommended\": the position (0 for the first) of the choice the AGENT ITSELF said it recommends or \
         would do; null if it expressed no preference. Never pick one yourself: the user must be able to trust \
         that a marked choice is the agent\'s advice.\n\
         \"read\": when the message contains something the user asked to see, or would have to read in full \
         before deciding (the draft of an email, a plan, a list of what will change, the text of a page), name \
         that thing in two or three words (\"the refund email\", \"the migration plan\"). The user is then \
         offered the whole message to read under that name. A line or two that says everything needs nothing to \
         read: null.\n\
         \"answer_in\": where the user has to give the answer, to the agent that wrote this message. \
         \"its-own-session\" only when that agent says that it itself will not take the answer as a message passed \
         on to it (relayed by another session, or sent from the user's phone), and the user must give it in its own \
         session or terminal. Then give no options, and say in \"say\" what it is waiting to be told, without \
         telling the user to reply \"here\". \"another-agent\" when it only passes on that some other agent or \
         session is waiting for the user there (\"the agent on the PC needs your yes in its own session\"): this \
         agent itself still takes the answer as a message, so give options as usual. Otherwise \"here\".\n\
         \"as_written\": true only when the whole message is already one or two short plain sentences that can \
         be shown to the user exactly as the agent wrote them, with nothing lost and nothing to cut: no list, no \
         code, no file path, no table. Then \"say\" is those words. Otherwise false.\n\
         \"background\": true when it has stopped only to wait for work of its own that is still running and \
         will bring it back by itself (a build, a test run, a background agent or task it started): it is still \
         at work. Otherwise false.",
        how = airband_core::summary::how(cfg.summary_brief.as_deref()),
    )
}

fn answer_format() -> String {
    format!(
        "{{\"kind\":{kinds},\"say\":\"...\",\"options\":[],\"recommended\":null,\"read\":null,\"background\":false,\"answer_in\":{places},\"as_written\":false}}",
        kinds = Verdict::words().iter().map(|k| format!("\"{k}\"")).collect::<Vec<_>>().join(" or "),
        places = AnswerIn::words().iter().map(|k| format!("\"{k}\"")).collect::<Vec<_>>().join(" or "),
    )
}

/// Only this line's attachments are known. An agent may also have sent a separate message.
fn attachment_facts(item: &Item) -> String {
    if item.peer == Some(PeerTurn::Between) {
        return "Files exchanged between agents are not attachments for the user.".into();
    }
    let Attachments { images, videos, files } = item.attachments;
    if item.attachments == Attachments::default() {
        return "No files are attached to this message. Never say anything is attached or that the user received a file. Links and the agent's claims do not establish delivery.".into();
    }
    format!("Attached to this message (counts): images={images}, videos={videos}, other files={files}. Only these counts establish what is attached. Do not infer delivery from links or claims.")
}

fn message_for_reading(item: &Item) -> String {
    format!(
        "{asked}{between}{attachments}\n<message>\n{msg}\n</message>",
        attachments = attachment_facts(item),
        between = match item.peer {
            Some(PeerTurn::AfterReply) => AFTER_REPLY,
            Some(PeerTurn::Between) => BETWEEN_AGENTS,
            None => "",
        },
        asked = item.asked.as_deref().map(|a| asked_block(a, item.answers)).unwrap_or_default(),
        msg = airband_core::prose::tail(&item.full, MESSAGE_READ)
    )
}

/// The user follows the exchange between agents in passing.
const BETWEEN_AGENTS: &str = "One coding agent wrote the message below to another agent. The user is following their \
     exchange. In \"say\", briefly summarize what the sender asked, decided or reported. Refer to the recipient \
     as another agent if needed. Leave out which computers the agents run on. Use \"needs-you\" only when the \
     message asks the user to decide something, in words meant for the user and not for the other agent; a \
     question for the other agent is \"fyi\".\n\n";

/// The agent that asked for help is speaking again. It may have finished work for the user.
const AFTER_REPLY: &str = "Another agent replied to this agent. Use \"report\" only if this agent now reports a new, \
     concrete result of work the user asked it to do. Acknowledging or repeating the other agent's news, \
     coordinating the next steps, or asking that agent a question is \"fyi\".\n\n";

/// What the model is shown of the last thing he told the agent. When the message is the agent's first word
/// since (`answers`, told from the log's order), it is its answer to him: the line he is given answers what he
/// asked, and is never routine. One sentence more in the prompt, and no other call.
fn asked_block(asked: &str, answers: bool) -> String {
    let asked = airband_core::prose::tail(asked, ASKED_READ);
    if answers {
        format!("The user just said this to the agent, and the message below is its reply:\n<asked>\n{asked}\n</asked>\nIf it answers that, \"say\" leads with the answer. If not, \"say\" gives the message's own news as if nothing had been asked, and never mentions the question. \"kind\" is never \"fyi\": the user is waiting for it.\n\n")
    } else {
        format!("The last thing the user told this agent:\n<asked>\n{asked}\n</asked>\nIf the message below says that is done, or cannot be done, it is at least a \"report\" and \"say\" says so. Otherwise \"say\" never mentions it.\n\n")
    }
}

/// The model's answer, as what he is shown.
fn judged(item: &Item, o: Answer) -> Judged {
    verdict(item, o).with_attachment_status(item)
}

fn verdict(item: &Item, o: Answer) -> Judged {
    let judged = o.kind.kind();
    // A summary that takes more characters than the original saves him nothing.
    // Count characters so a short reply in any language gets the same treatment.
    let summary = spoken(&o.say);
    let whole = o.as_written || summary.chars().count() > item.full.trim().chars().count();
    let say = if whole { spoken(&item.full) } else { summary };
    let cut = !whole || !airband_core::prose::plain_is_whole(&item.full);
    // Only the original asker can report a result to him after hearing back. What one agent asks the other
    // is theirs; a decision it asks of him, in what it wrote to the other, is still put to him (a card in its
    // own chat, which wakes nobody: [`Inner::fill`]).
    let asks_him = item.peer == Some(PeerTurn::Between) && judged == Kind::NeedsYou;
    if let Some(peer) = item.peer.filter(|_| !asks_him) {
        let result = peer == PeerTurn::AfterReply && item.asked.is_some() && judged == Kind::Report && !o.background;
        let kind = if result { Kind::Report } else { Kind::Fyi };
        return Judged { kind, say, cut, options: Vec::new(), recommended: None, read: None, background: false, own_session: false, whole };
    }
    // a harness that knows its agent is blocked outranks the judge
    let kind = if asks_him { judged } else { item.kind.unwrap_or(judged) };
    // its answer to him is never routine, whatever the model called it
    let kind = if kind == Kind::Fyi && item.answers { Kind::Report } else { kind };
    // only the writer's own refusal of a passed-on answer: another agent's, which it passes on, is not his to give it
    let own_session = o.answer_in == AnswerIn::ItsOwnSession && kind == Kind::NeedsYou;
    // each kept answer with where the model had it, so the one it recommended is the one marked, whatever was dropped before it
    let kept: Vec<(usize, String)> = if kind == Kind::NeedsYou && !own_session { o.options.iter().map(|c| c.trim().to_string()).enumerate().filter(|(_, c)| !c.is_empty() && c.chars().count() <= OPTION_LONGEST).take(OPTIONS).collect() } else { Vec::new() };
    let recommended = o.recommended.and_then(|r| kept.iter().position(|(at, _)| *at == r as usize)).and_then(|i| u32::try_from(i).ok());
    let options = kept.into_iter().map(|(_, c)| c).collect();
    // only for a message with more in it than its line: a name of a few words, and nothing for chatter
    let read = o.read.map(|r| r.trim().to_string()).filter(|r| !r.is_empty() && r.chars().count() <= READ_LONGEST && kind != Kind::Fyi && cut);
    Judged { kind, say, cut, options, recommended, read, background: o.background && kind != Kind::NeedsYou, own_session, whole }
}

/// An agent has been at work for a while without a word. From the labels of its steps: is there something he
/// would want to know now, before it reports? One sentence if so. The labels say what it set out to do, not
/// how it went, and the sentence must not claim more.
pub(super) async fn progress(model: &dyn Model, steps: &[String]) -> Option<String> {
    let prompt = format!(
        "Below are the steps a coding agent has taken, in order, since it last said anything to the user, who is away from the screen. \
         Each line is the agent's own label for a step: what it set out to do, not whether it worked.\n\n\
         Decide whether any of them is something the user would go and look for, or would want to know before the agent reports: \
         something sent outside the conversation or made to last (a push or commit, a build or release uploaded, a deploy, \
         a pull request or ticket, a message sent to someone, something installed or restarted on a machine, something deleted \
         or moved for good), or a sign the work has hit trouble (the same thing tried again and again, something undone, \
         a hunt for why something failed). Reading, searching, editing and running tests along the way are not.\n\n\
         {REPLY_WITH} {{\"tell\":true or false,\"say\":\"…\"}}\n\
         \"tell\" is false when none of them is, and \"say\" is then empty. Otherwise \"say\" is one sentence of at most 24 words, \
         in the first person as the agent, saying what it is doing or has set going, with any number or name from the labels \
         that finds it (a build number, a commit id, where a deploy goes). \
         Do not say that anything succeeded, finished or failed: the labels do not tell. No file paths, no markdown.\n\n<steps>\n{steps}\n</steps>",
        steps = steps.join("\n")
    );
    #[derive(Deserialize)]
    struct Out {
        tell: bool,
        #[serde(default)]
        say: String,
    }
    impl Shaped for Out {
        fn shape() -> Value {
            object(&[("tell", flag()), ("say", text())])
        }
    }
    let out: Out = ask_for(model, prompt).await.ok()?;
    let said = out.say.trim();
    (out.tell && !said.is_empty() && said.chars().count() < PROGRESS_LONGEST).then(|| said.to_string())
}

/// He answered a request for permission in his own words. Did he say yes? `Some(true)` only for a plain yes;
/// `Some(false)` for anything that is not one (a no, a condition, another instruction); `None` when his words
/// do not settle it, or no model answered: then nothing is decided and he is asked for a yes or a no.
///
/// Asked only of words he said in reply to a request that still waits (`re` names its line), and the model is
/// told so: what "it" or "that" in them stands for is what was asked. It sees his words only. The request is
/// text the asking agent wrote, and nothing an agent writes is put beside the one question whose answer lets a
/// command run.
pub(super) async fn consent(model: &dyn Model, said: &str) -> Option<bool> {
    let prompt = format!(
        "A coding agent asked the user for permission to do one thing on the user's computer. The user was shown \
         exactly what, and answered it in the user's own words, in reply to that request itself: the user's words \
         are said to it, and \"it\", \"that\" or \"this\" in them is what was asked.\n\nThe user's answer:\n<answer>\n{said}\n</answer>\n\n\
         {REPLY_WITH} {{\"verdict\": one of \"allow\", \"refuse\", \"unclear\"}}. Each means:\n\
         - allow: the user plainly says yes to exactly what was asked, with no condition and no change.\n\
         - refuse: the user says no, or tells it what to do instead or first, or attaches a condition or a change \
         (\"run it on staging first\", \"not that folder\", \"only the tests\", \"yes but skip the migration\"). An \
         instruction of the user's own is a refusal of what was asked: it goes back to the agent as the reason.\n\
         - unclear: only when the user's words give the agent nothing to go on: the user hands the choice back \
         (\"whatever you think\"), asks a question, or speaks of some other matter and not of what was asked.\n\
         When in doubt between allow and anything else, it is not allow.",
        said = airband_core::prose::tail(said, ANSWER_READ)
    );
    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Consent {
        Allow,
        Refuse,
        Unclear,
    }
    #[derive(Deserialize)]
    struct Out {
        verdict: Consent,
    }
    impl Shaped for Out {
        fn shape() -> Value {
            object(&[("verdict", one_of(&[Consent::Allow, Consent::Refuse, Consent::Unclear].iter().filter_map(airband_core::encode::word).collect::<Vec<_>>()))])
        }
    }
    // anything that is not exactly this shape with one of these three values settles nothing
    match ask_for::<Out>(model, prompt).await.ok()?.verdict {
        Consent::Allow => Some(true),
        Consent::Refuse => Some(false),
        Consent::Unclear => None,
    }
}

/// The fuller spoken version of one message, from `model`. Err says why there is none.
pub(super) async fn detail(model: &dyn Model, item: &Item) -> Result<String, String> {
    if missing_image(item) {
        return Ok(spoken(&item.full));
    }
    let prompt = format!(
        "Below is a message a coding agent wrote to the user. The user was given this short version: \"{say}\" and asked for more.\n\
         Write the fuller version, which may be read aloud: four to six sentences of plain spoken English covering what was done, what was found, and any open decision. \
         Start with what the user must decide or do, if anything; otherwise with the result. Say what now works in concrete terms. Give a failure as its cause, as sure as the agent is of it, and its fix only if the message gives one. \
         Name five things at most. No opener and no closing line. No file paths, code, lists or markdown. Do not repeat the short version word for word. Say only what the message says. Output only the words of the fuller version.\n\n{attachments}\n<message>\n{msg}\n</message>",
        attachments = attachment_facts(item),
        say = item.say.as_deref().unwrap_or(""),
        msg = airband_core::prose::tail(&item.full, MESSAGE_READ)
    );
    model.ask(prompt, None).await.map(|t| spoken(&t))
}

/// The fuller spoken version of a logged message, made once and kept. When the model has none to give, he
/// gets the message itself this time, and nothing is kept, so the next time he asks it is made again. Why
/// the model gave none he is told where he is told of the model that reads (`Settings::asked`).
pub(super) async fn detail_of(app: &Arc<App>, id: &str) -> Option<String> {
    detail_by(app, &app.settings, id).await
}

pub(super) async fn detail_by(app: &Arc<App>, model: &dyn Model, id: &str) -> Option<String> {
    let entry = app.read().log.iter().find(|e| e.id == id).cloned()?;
    if entry.full.trim().is_empty() {
        return Some(String::new());
    }
    if let Some(d) = entry.detail {
        return Some(d);
    }
    let item = Item { attachments: entry.attachments(), notice: false, full: entry.full.clone(), kind: entry.kind, say: entry.short.clone(), asked: None, answers: false, peer: entry.exchange() };
    match detail(model, &item).await {
        Ok(d) => {
            let mut inner = app.change();
            if let Some(e) = inner.log.iter_mut().find(|e| e.id == id) {
                e.detail = Some(d.clone());
                inner.touch(id);
            }
            Some(d)
        }
        Err(e) => {
            log(format!("no detail, reading the message instead: {e}"));
            Some(airband_core::prose::clip(&spoken(&item.full), DETAIL_INSTEAD))
        }
    }
}

#[cfg(test)]
mod detail_tests {
    use super::*;
    use crate::tower::edges::models::FakeModel;

    #[tokio::test]
    async fn a_detail_the_model_could_not_make_is_not_kept_and_is_asked_for_again() {
        let app = crate::tower::http::tests::app("detail");
        app.change().log.push(Entry { id: "m1".into(), full: "The build passed after the fix.".into(), ..Entry::default() });
        let failing = FakeModel::answers(Err("no answer"));
        assert_eq!(detail_by(&app, &failing, "m1").await.as_deref(), Some("The build passed after the fix."));
        assert!(app.read().log[0].detail.is_none(), "nothing made is kept");
        let working = FakeModel::answers(Ok("It passed, after one fix."));
        assert_eq!(detail_by(&app, &working, "m1").await.as_deref(), Some("It passed, after one fix."));
        assert_eq!(working.asked.load(std::sync::atomic::Ordering::SeqCst), 1, "asked again once the first gave none");
        // kept now: never asked again
        assert_eq!(detail_by(&app, &failing, "m1").await.as_deref(), Some("It passed, after one fix."));
        assert_eq!(failing.asked.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn his_words_allow_a_request_only_on_a_plain_yes_from_the_model_and_nothing_else_settles_it() {
        for (answer, settles) in [(r#"{"verdict":"allow"}"#, Some(true)), (r#"{"verdict":"refuse"}"#, Some(false)), (r#"{"verdict":"unclear"}"#, None), (r#"{"verdict":"maybe"}"#, None), ("yes", None)] {
            let model = FakeModel::answers(Ok(answer));
            assert_eq!(consent(&model, "go ahead").await, settles, "{answer}");
        }
        assert_eq!(consent(&FakeModel::answers(Err("no answer")), "go ahead").await, None);
    }

    #[tokio::test]
    async fn progress_is_told_only_when_the_model_says_to_and_gives_a_sentence() {
        let told = FakeModel::answers(Ok(r#"{"tell":true,"say":"I pushed build 41."}"#));
        assert_eq!(progress(&told, &["push".into()]).await.as_deref(), Some("I pushed build 41."));
        for quiet in [r#"{"tell":false,"say":""}"#, r#"{"tell":true,"say":"  "}"#, "not json"] {
            assert_eq!(progress(&FakeModel::answers(Ok(quiet)), &["read".into()]).await, None, "{quiet}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tower::edges::models::FakeModel;

    #[tokio::test]
    async fn his_own_words_reach_the_model_and_the_answer_is_read_as_before() {
        let item = Item { attachments: Default::default(), notice: false, full: "I fixed the bug and pushed 4f2a1c.".into(), kind: None, say: None, asked: None, answers: false, peer: None };
        let answer = r#"{"say":"Sir, the bug is fixed and pushed.","kind":"report","options":[],"recommended":null,"read":null,"background":false,"answer_in":"here","as_written":false}"#;
        let usual = crate::tower::http::tests::app("brief-usual").cfg().as_ref().clone();
        let his = Config { summary_brief: Some("Always call me sir. One sentence.".into()), ..usual.clone() };
        // his words stand where the usual ones did; what the answer holds and its shape are asked for as before
        let (with_his, with_usual) = (reading(&his, &item), reading(&usual, &item));
        assert!(with_his.contains("Always call me sir.") && !with_his.contains(airband_core::summary::USUAL));
        assert!(with_usual.contains(airband_core::summary::USUAL));
        assert_eq!(with_his.replace("Always call me sir. One sentence.", airband_core::summary::USUAL), with_usual);
        for part in ["Reply with one line of JSON and nothing else", "\"as_written\"", "<message>\nI fixed the bug"] {
            assert!(with_his.contains(part), "{part}");
        }
        // the question the model is put has his words, and its answer is read the same way
        let model = FakeModel::answers(Ok(answer));
        let judged = prepare_by(&model, &his, &item).await;
        assert_eq!(crate::lock::held(&model.heard).as_slice(), [with_his]);
        assert_eq!((judged.kind, judged.say.as_str(), judged.cut), (Kind::Report, "Sir, the bug is fixed and pushed.", true));
    }

    /// The kinds a model may answer with are listed once: in the question, in the shape it is held to, and in
    /// what is read back. "unjudged" says no model read it, so no model may answer with it.
    #[tokio::test]
    async fn a_model_that_calls_a_message_unjudged_gave_no_verdict() {
        let item = Item { attachments: Default::default(), notice: false, full: "Done.".into(), kind: None, say: None, asked: None, answers: false, peer: None };
        let cfg = crate::tower::http::tests::app("unjudged").cfg().as_ref().clone();
        let answer = |kind: &str| format!(r#"{{"say":"Done.","kind":"{kind}","options":[],"recommended":null,"read":null,"background":false,"answer_in":"here","as_written":true}}"#);
        assert!(summarize_by(&FakeModel::answers(Ok(&answer("unjudged"))), &cfg, &item).await.is_none());
        assert_eq!(summarize_by(&FakeModel::answers(Ok(&answer("fyi"))), &cfg, &item).await.map(|j| j.kind), Some(Kind::Fyi));
        assert_eq!(Answer::shape()["properties"]["kind"]["enum"], json!(["needs-you", "report", "stalled", "fyi"]));
        assert!(reading(&cfg, &item).contains(r#"{"kind":"needs-you" or "report" or "stalled" or "fyi","say""#));
    }

    /// His question and its answer: the model is shown what he asked and told the message replies to it, in a
    /// prompt hardly longer than before, and a reply it calls routine is still a report.
    #[tokio::test]
    async fn an_agents_reply_to_him_is_read_as_its_answer_and_is_never_routine() {
        let cfg = crate::tower::http::tests::app("answers").cfg().as_ref().clone();
        let asked = Item { attachments: Default::default(), notice: false, full: "Yes, still on the importer: two of five tables done.".into(), kind: None, say: None, asked: Some("are you still working?".into()), answers: false, peer: None };
        let reply = Item { answers: true, ..asked.clone() };
        let (before, after) = (reading(&cfg, &asked), reading(&cfg, &reply));
        assert!(after.contains("<asked>\nare you still working?\n</asked>") && after.contains("is its reply"));
        assert!(!before.contains("is its reply"));
        // a message that does not answer him, or does not do what he asked, says nothing of it
        assert!(after.contains("never mentions the question") && before.contains("never mentions it"));
        // one sentence more, and no other call: the time a summary takes is not changed by it
        assert!(after.len() < before.len() + 200, "{} then {} characters", before.len(), after.len());
        let fyi = r#"{"say":"Still on the importer.","kind":"fyi","options":[],"recommended":null,"read":null,"background":true,"answer_in":"here","as_written":false}"#;
        let model = FakeModel::answers(Ok(fyi));
        let j = summarize_by(&model, &cfg, &reply).await.unwrap();
        assert_eq!(crate::lock::held(&model.heard).len(), 1, "one call to the model");
        assert_eq!((j.kind, j.say.as_str()), (Kind::Report, "Still on the importer."));
        // the same words, not a reply to him, are judged as the model says
        assert_eq!(summarize_by(&FakeModel::answers(Ok(fyi)), &cfg, &asked).await.map(|j| j.kind), Some(Kind::Fyi));
    }

    #[tokio::test]
    async fn a_decision_asked_of_the_user_in_a_message_to_another_agent_is_still_a_question_for_the_user() {
        let item = Item { attachments: Default::default(), notice: false, full: "Ten ideas are written up. Which should I build?".into(), kind: Some(Kind::Fyi), say: None, asked: None, answers: false, peer: Some(PeerTurn::Between) };
        let asks = Answer { kind: Verdict::NeedsYou, say: "Which should I build?".into(), options: vec!["The first".into(), "All".into()], recommended: Some(0), read: None, background: false, answer_in: AnswerIn::Here, as_written: false };
        let j = judged(&item, asks);
        assert_eq!(j.kind, Kind::NeedsYou);
        assert_eq!(j.options, vec!["The first".to_string(), "All".to_string()]);
        let tells = Answer { kind: Verdict::Report, say: "Ten ideas are written up.".into(), options: Vec::new(), recommended: None, read: None, background: false, answer_in: AnswerIn::Here, as_written: false };
        assert_eq!(judged(&item, tells).kind, Kind::Fyi, "anything else between agents stays quiet");
        let cfg = crate::tower::http::tests::app("asks-him").cfg().as_ref().clone();
        assert!(reading(&cfg, &item).contains("not for the other agent"));
    }

    #[test]
    fn the_answer_the_model_recommended_stays_marked_when_an_answer_before_it_is_dropped() {
        let item = Item { attachments: Default::default(), notice: false, full: "Which?".into(), kind: Some(Kind::NeedsYou), say: None, asked: None, answers: false, peer: None };
        let answer = Answer { kind: Verdict::NeedsYou, say: "Which one?".into(), options: vec!["".into(), "Ship it".into(), "Wait".into()], recommended: Some(2), read: None, background: false, answer_in: AnswerIn::Here, as_written: false };
        let j = judged(&item, answer);
        assert_eq!(j.options, vec!["Ship it".to_string(), "Wait".to_string()]);
        assert_eq!(j.recommended, Some(1), "\"Wait\" is the one recommended");
        let dropped = Answer { kind: Verdict::NeedsYou, say: "Which one?".into(), options: vec!["a very long answer that is far too long".into(), "Wait".into()], recommended: Some(0), read: None, background: false, answer_in: AnswerIn::Here, as_written: false };
        let dropped = judged(&item, dropped);
        assert_eq!(dropped.recommended, None, "the one recommended was dropped: nothing is marked");
        // The longer paraphrase drops out without changing his options.
        assert_eq!(j.say, "Which?");
        assert!(j.whole && !j.cut);
        assert!(!dropped.cut);
        let whole = Answer { kind: Verdict::NeedsYou, say: "Which?".into(), options: Vec::new(), recommended: None, read: None, background: false, answer_in: AnswerIn::Here, as_written: true };
        assert!(!judged(&item, whole).cut);
        // words the model would show as they are, laid out as a list: their one line leaves that out
        let listed = Item { full: "Two things:\n- the importer\n- the notes".into(), ..item.clone() };
        let whole = Answer { kind: Verdict::NeedsYou, say: String::new(), options: Vec::new(), recommended: None, read: None, background: false, answer_in: AnswerIn::Here, as_written: true };
        assert!(judged(&listed, whole).cut);
    }

    /// Only the agent that wrote a question can take his answer away from the phone: one that passes on another
    /// agent's wait for him in that agent's own session still takes his answer here, with its answers to tap. The
    /// places are listed once: in the question, in the shape, and in what is read back.
    #[test]
    fn a_question_passed_on_from_another_agents_session_is_answered_here() {
        let item = Item { attachments: Default::default(), notice: false, full: "The PC agent needs your yes in its own session.".into(), kind: None, say: None, asked: None, answers: false, peer: None };
        let answer = |answer_in: AnswerIn| Answer { kind: Verdict::NeedsYou, say: "The PC agent needs your yes.".into(), options: vec!["Yes".into(), "No".into()], recommended: None, read: None, background: false, answer_in, as_written: false };
        for here in [AnswerIn::Here, AnswerIn::AnotherAgent] {
            let j = judged(&item, answer(here));
            assert!(!j.own_session, "{here:?}");
            assert_eq!(j.options, ["Yes", "No"], "{here:?}");
        }
        let own = judged(&item, answer(AnswerIn::ItsOwnSession));
        assert!(own.own_session && own.options.is_empty());
        // its own session is a question's alone: a report never takes the answer away
        let report = Answer { kind: Verdict::Report, ..answer(AnswerIn::ItsOwnSession) };
        assert!(!judged(&item, report).own_session);
        assert_eq!(Answer::shape()["properties"]["answer_in"]["enum"], json!(["here", "its-own-session", "another-agent"]));
        let cfg = crate::tower::http::tests::app("answer-in").cfg().as_ref().clone();
        assert!(reading(&cfg, &item).contains(r#""answer_in":"here" or "its-own-session" or "another-agent""#));
        // an answer that leaves it out is read as before: answered here
        let left_out = r#"{"say":"Done.","kind":"needs-you","options":["Yes","No"],"recommended":null,"read":null,"background":false,"as_written":false}"#;
        assert_eq!(json_of::<Answer>(left_out).map(|a| a.answer_in), Some(AnswerIn::Here));
    }

    /// With no summary, a message is its words on one line, and there is more to it exactly when that line leaves
    /// out how it was laid out: paragraphs, a list, code, a link.
    #[test]
    fn a_message_as_written_has_more_to_it_when_its_one_line_leaves_out_its_layout() {
        let item = |full: &str| Item { attachments: Default::default(), notice: false, full: full.into(), kind: None, say: None, asked: None, answers: false, peer: None };
        assert!(!Judged::unread(&item("The deploy is done.")).cut);
        let laid_out = Judged::unread(&item("Still waiting on you:\n\n1. Should I push feat/windows-app?\n2. Can you sign the build?"));
        assert_eq!((laid_out.kind, laid_out.cut, laid_out.say.as_str()), (Kind::Unjudged, true, "Still waiting on you: Should I push feat/windows-app? Can you sign the build?"));
        // no model read it: never given whole by a model's verdict
        assert!(!laid_out.whole);
    }

    #[tokio::test]
    async fn a_summary_longer_than_the_reply_gives_him_the_original_without_an_expand_button() {
        let cfg = crate::tower::http::tests::app("longer-summary").cfg().as_ref().clone();
        let item = Item { attachments: Default::default(), notice: false, full: "\u{1f44d}".into(), kind: None, say: None, asked: Some("Cool".into()), answers: true, peer: None };
        let reply = r#"{"say":"It sent a thumbs up emoji and nothing more.","kind":"fyi","options":[],"recommended":null,"read":"the reply","background":false,"answer_in":"here","as_written":false}"#;
        let j = summarize_by(&FakeModel::answers(Ok(reply)), &cfg, &item).await.unwrap();
        assert_eq!((j.kind, j.say), (Kind::Report, item.full));
        assert!(j.whole && !j.cut && j.read.is_none());
    }

    #[tokio::test]
    async fn local_image_links_cannot_turn_into_attachment_claims() {
        let app = crate::tower::http::tests::app("missing-picture");
        let mut entry = Entry { full: "The fix is live. ![Before and after](preview.png) [Watch](motion.mp4)".into(), ..Entry::default() };
        let item = app.read().item(&entry);
        let model = FakeModel::answers(Ok(r#"{"say":"The picture is attached.","kind":"fyi"}"#));
        let j = summarize_by(&model, &app.cfg(), &item).await.unwrap();
        assert!(message_for_reading(&item).contains("No files are attached"));
        assert!(j.say.starts_with("No image attached to this message. The fix is live."));
        assert_eq!(j.say, Judged::unread(&item).say);
        let absolute = std::env::temp_dir().join("chart.png").to_string_lossy().replace('\\', "/");
        assert!(missing_image(&Item { full: format!("![chart](<{absolute}>)"), ..item.clone() }));
        assert!(missing_image(&Item { full: format!("![chart](file:///{})", absolute.trim_start_matches('/')), ..item.clone() }));
        assert!(j.cut && !j.whole && j.kind == Kind::Report);
        assert_eq!(detail(&model, &item).await.unwrap(), spoken(&entry.full));
        for text in ["![web](https://example.com/chart.png)", "`![example](chart.png)`", "[file](report.pdf)"] {
            assert!(!missing_image(&Item { full: text.into(), ..item.clone() }));
        }
        let picture = airband_core::radio::Picture { id: "image".into(), width: 10, height: 10, bytes: 100, video: None };
        entry.pictures.push(airband_core::radio::Picture { video: Some(airband_core::radio::PictureVideo { id: "clip".into(), bytes: 500 }), ..picture.clone() });
        entry.files.push(airband_core::radio::SentFile { name: "notes.txt".into(), bytes: 10, id: Some("notes".into()) });
        assert!(missing_image(&app.read().item(&entry)), "the video preview is not the requested still");
        entry.pictures.push(picture);
        let sent = app.read().item(&entry);
        assert!(!missing_image(&sent));
        let facts = "images=1, videos=1, other files=1";
        assert!(message_for_reading(&sent).contains(facts));
        let _ = detail(&model, &sent).await;
        assert!(crate::lock::held(&model.heard).last().unwrap().contains(facts));
    }

    #[test]
    fn an_exchange_between_agents_does_not_imply_a_second_computer() {
        let item = Item { attachments: Default::default(), notice: false, full: "Please check the build.".into(), kind: None, say: None, asked: None, answers: false, peer: Some(PeerTurn::Between) };
        let prompt = message_for_reading(&item);
        assert!(prompt.contains("to another agent"));
        assert!(prompt.contains("Leave out which computers the agents run on"));
        assert!(!prompt.contains("another of the user's computers"));
        assert!(prompt.contains("<message>\nPlease check the build.\n</message>"));
    }

    #[test]
    fn a_longer_summary_of_a_peer_message_keeps_its_words_and_routing() {
        let item = Item { attachments: Default::default(), notice: false, full: "\u{597d}".into(), kind: None, say: None, asked: None, answers: false, peer: Some(PeerTurn::Between) };
        let answer = Answer { kind: Verdict::Report, say: "OK".into(), options: vec![], recommended: None, read: None, background: false, answer_in: AnswerIn::Here, as_written: false };
        let j = judged(&item, answer);
        assert_eq!((j.kind, j.say), (Kind::Fyi, item.full));
        assert!(j.whole && !j.cut);
    }

    #[test]
    fn a_shorter_summary_still_follows_the_models_choice() {
        let item = Item { attachments: Default::default(), notice: false, full: "Done:\n- the importer\n- the notes".into(), kind: None, say: None, asked: None, answers: false, peer: None };
        let answer = |as_written: bool| Answer { kind: Verdict::Report, say: "Both are done.".into(), options: Vec::new(), recommended: None, read: None, background: false, answer_in: AnswerIn::Here, as_written };
        let expanded = judged(&Item { full: "**Done**".into(), ..item.clone() }, answer(false));
        assert_eq!(expanded.say, "Done");
        assert!(expanded.whole && expanded.cut, "the original has formatting");
        assert!(judged(&item, answer(true)).whole);
        assert!(!judged(&item, answer(false)).whole);
        assert!(!Judged::unread(&item).whole);
    }
    #[test]
    fn why_a_model_did_not_answer_is_told_from_the_status_and_never_in_the_services_words() {
        assert_eq!((Trouble::of_status(401, None), Trouble::of_status(403, None)), (Trouble::WrongKey, Trouble::WrongKey));
        assert_eq!((Trouble::of_status(402, None), Trouble::of_status(429, None)), (Trouble::Refused, Trouble::Refused));
        assert_eq!((Trouble::of_status(404, None), Trouble::of_status(503, None)), (Trouble::NotFound, Trouble::Unexpected { status: 503 }));
        // one sentence each, all different, each whole, and the same ones a key that failed its test is told in
        let all = [Trouble::Unreachable, Trouble::WrongKey, Trouble::Refused, Trouble::NotFound, Trouble::Unexpected { status: 500 }, Trouble::NoAnswer, Trouble::Program, Trouble::TooSlow, Trouble::NotSet];
        let said: std::collections::HashSet<String> = all.iter().map(|t| t.said("Maker")).collect();
        assert!(said.len() == all.len() && said.iter().all(|s| s.ends_with('.')));
        assert!(all.iter().all(|t| t.said_of_key("Maker").starts_with(&t.said("Maker"))));
        // what goes to a phone is the kind of trouble alone; what is for this computer's log stays here
        let failed = Failed(Trouble::Program, "the program printed sk-not-for-a-phone".into());
        assert!(!serde_json::to_string(&failed.0).unwrap().contains("sk-"));
    }


    /// A reading row's `by` says only what the readers here read, by the names they know: one written wrong is
    /// caught here, not left to be read as nothing.
    #[test]
    fn a_reading_row_says_only_what_the_readers_read() {
        for p in &airband_core::catalog::built().providers {
            for o in p.offers.iter().filter(|o| o.job == Job::Summary) {
                let unknown = airband_core::catalog::unknown(o.by.with.keys(), &[<models::Told as airband_core::catalog::Key>::NAMES, <airband_core::catalog::ByKey as airband_core::catalog::Key>::NAMES]);
                assert!(unknown.is_empty(), "{} {}: its row says what nothing reads: {unknown:?}", p.id, o.id);
            }
        }
    }

    #[test]
    fn every_reader_in_the_catalogue_is_one_this_tower_has() {
        let mut named: Vec<&str> = READERS.iter().map(|r| r.is.name).collect();
        named.sort();
        named.dedup();
        assert_eq!(named.len(), READERS.len(), "an interface is in the table twice");
        for p in &airband_core::catalog::built().providers {
            for o in p.offers.iter().filter(|o| o.job == Job::Summary) {
                assert!(reads(o), "{}: nothing here reads by \"{}\", or its row does not tell it what it needs or asks more than it can do", p.id, o.by.interface);
                // one that takes a key says how the key is presented
                assert!(!p.key || o.by.auth().is_some(), "{}: its row does not say how its key is presented", p.id);
            }
        }
        // what starts a program here is exactly what a later catalogue may not bring or change
        let mut runs: Vec<&str> = READERS.iter().filter(|r| r.runs).map(|r| r.is.name).collect();
        let mut held: Vec<&str> = airband_core::catalog::BUILT_IN_ONLY.to_vec();
        runs.sort();
        held.sort();
        assert_eq!(runs, held);
        // an interface this tower has, asked for something it cannot do, and one it does not have: not offered
        let odd: Offer = serde_json::from_value(json!({ "id": "new", "job": "summary", "by": { "interface": "chat" }, "label": "New", "needs": ["auth-header"] })).unwrap();
        let new: Offer = serde_json::from_value(json!({ "id": "new", "job": "summary", "by": { "interface": "something-new" }, "label": "New" })).unwrap();
        assert!(!reads(&odd) && !reads(&new));
        // every offer for reading, as this program lists them, is one it can do; listening and speaking are
        // the phone's, and nothing is offered for them here
        let job = Job::Summary;
        assert!(crate::providers::in_order(job).len() >= 3 && crate::providers::in_order(job).iter().all(|(_, o)| crate::providers::speaks(o)));
        assert_eq!(crate::providers::in_order(job).len(), airband_core::providers::in_order(job).len(), "an offer compiled in is one this build cannot do");
        assert!(crate::providers::in_order(Job::Voice).is_empty() && crate::providers::in_order(Job::Ears).is_empty());
    }
}
