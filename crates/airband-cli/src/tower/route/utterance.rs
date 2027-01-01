//! Something he said, from a radio: an answer to a request for leave, a new agent, a control, or words for agents.
//! Each step below either settles it and answers, or hands on to the next.
use super::*;
mod handing;
use handing::{kept, send};

/// What an agent is told when he sent it files and said nothing: the tower's note, not his words.
const WORDLESS: &str = "(The user sent this with no words.)";

fn say(s: String) -> Reply {
    reply(s, false)
}
fn ask(s: String) -> Reply {
    reply(s, true)
}

/// Who his words are for, as far as that has been worked out.
struct Addressed {
    /// His words, without the tags that named who they are for.
    rest: String,
    /// Where each file that came with them is on this computer, for whoever they go to.
    files: String,
    /// The agents he named, by tag or on his screen.
    named: Vec<Session>,
    /// Whoever it goes to.
    targets: Vec<Session>,
    roster: String,
    /// Every agent's callsign, for asking him who it is for, and its id, in the same order.
    names: Vec<String>,
    everyone: Vec<String>,
    /// How many messages are waiting on him.
    pending: usize,
    /// These are the words he was asked "Who is that for?" about, by that question's id: what he said now
    /// answered it.
    settles: Option<airband_core::ids::QuestionId>,
}

/// `said.id` is the utterance's own id: deliveries are recorded against it, so a retry after a crash can tell that
/// the message already reached its agent. `said.label` is the button's words when this is a quick message: the
/// chat shows those, and the agent gets `text`.
pub(in crate::tower) async fn on_utterance(app: &Arc<App>, radio: &str, text: &str, said: &airband_core::radio::Utterance) -> Reply {
    // nothing said: no words, no files, no button, nobody picked. A button or a pick with no words is something
    // said, and goes on
    if text.trim().is_empty() && said.attachments.is_empty() && said.act.is_none() && said.to.is_empty() {
        return Reply::default();
    }
    let began = std::time::Instant::now();
    if let Some(reply) = leave(app, radio, text, said).await {
        return reply;
    }
    if let Some(reply) = screen_menu(app, text, said).await {
        return reply;
    }
    // files that came with his words: where each is on this computer, for whoever the words go to, and the
    // pictures to show beside them in the chat
    let (files, shown_files) = match app.attachments.describe(&said.attachments).await {
        Ok(mut described) => (std::mem::take(&mut described.told), described),
        Err(why) => return Reply { undelivered: Some(Box::new(Undelivered::Files)), ..say(why) },
    };
    // starting a new agent comes next: it is addressed to the tower, not to anyone on the radio
    // A message addressed by id (or directly replying to an agent's message) goes to that agent or comes back
    // undelivered. It never needs the folder list for a possible new agent — except when answering a launch
    // follow-up question card (which carries its question id in `re`).
    let projects = if (said.to.is_empty() && said.re.is_none()) || matches!(said.act, Some(Act::Launch(_))) || app.read().has_launch_question_for(said) { app.launchable() } else { Vec::new() };
    if let Some(reply) = new_agent(app, radio, text, said, &files, &shown_files, &projects).await {
        return reply;
    }
    let control = match said.act {
        Some(Act::Control { control }) => Some(control),
        _ => None,
    };
    let prepared = began.elapsed();
    let mut to = match addressed(app, radio, text, said, control, files, &shown_files, &projects).await {
        Ok(to) => to,
        Err(reply) => return reply,
    };
    // A poke sets going again the agents he explicitly named, or everyone who has stopped without finishing or
    // asking in the room he is looking at (or all of them). From here on it is an ordinary message to those agents.
    let shown = said.label.clone();
    let mut control = control;
    if control == Some(Control::Poke) {
        to.targets = if to.named.is_empty() {
            let stopped = app.read().stalled();
            let room = said.scope.as_deref();
            stopped.into_iter().filter(|s| s.in_room(room)).collect()
        } else {
            to.named.clone()
        };
        if to.targets.is_empty() {
            return Reply { effect: Some(Box::new(Effect::NobodyStopped)), ..say("Nobody has stopped.".into()) };
        }
        control = None;
        // what the agents are told is always the same; the chat shows the radio's line for it ("Poked shop
        // two") when it gave one, and what was sent when not: there is nothing more behind it to open
        to.rest = airband_core::routing::KEEP_GOING.into();
    }
    // a button that hands the decision back: the agent is told so in the tower's words, whatever came with it
    if let Some(words) = button_words(said.act.as_ref()) {
        to.rest = words.into();
    }
    if let Some(control) = control {
        log(format!("← radio: {} characters → the control {control:?}", text.chars().count()));
        return controlled(app, radio, control, &to).await;
    }
    // files with no words: the files are the message. The agent is told so by the tower, in the tower's own
    // voice; no words are put in his mouth, and the chat shows the files alone.
    let wordless = to.rest.is_empty() && !to.files.is_empty();
    if to.rest.is_empty() && !wordless {
        return match to.named.as_slice() {
            [one] => ask(format!("{}, go ahead.", airband_core::prose::capital(&app.read().called(one).said))),
            _ => say(String::new()),
        };
    }
    if to.targets.is_empty() {
        // asked who among all of them, by id: a radio keeps his words as not delivered until he says
        return if to.names.is_empty() { nobody_running() } else { Reply { ask: to.everyone.iter().map(Into::into).collect(), ..ask(Say::WhoFor(&to.names).said()) } };
    }
    let routed = began.elapsed();
    // words he said aloud to one agent may ask its tool to run one of its commands: given to it as the tool takes one
    // (skip when answering a question card directly unless he explicitly started with `/`)
    if said.spoken && !wordless
        && (said.re.is_none() || to.rest.trim().starts_with('/'))
        && let [one] = to.targets.as_slice()
        && let Some(command) = command::read(app, one, &to.rest).await
    {
        to.rest = command;
    }
    let ready = began.elapsed();
    if ready >= std::time::Duration::from_secs(2) {
        log(format!("slow message before delivery: preparation {} ms, routing {} ms, command check {} ms",
            prepared.as_millis(), (routed - prepared).as_millis(), (ready - routed).as_millis()));
    }
    // his words by their length only, and who they are for by id: what he says is never written in the log.
    // What came of handing them over is logged once that is known (`send`, `kept`)
    log(format!("← radio: {} characters for {}", to.rest.chars().count(), ids_of(&to.targets)));
    // The line in the chat takes the id the radio gave what he said, when it is not in use: the radio can then
    // tell that the message it is still showing as on its way has arrived, and swap one for the other without a gap.
    let message_id = app.read().his_line_id(&said.id);
    let reached = send(app, &to, wordless, said.re.as_deref(), &message_id, &said.id).await;
    kept(app, radio, &to, &said.id, message_id, reached, shown, shown_files)
}

/// His switch for leaving every question to the agent that asked it (`Config::your_call_all`): each question
/// that waits on him is answered as his YOLO button answers it, once. A request for leave is not a question
/// (it has its own switch), and neither is a note that an agent waits at its keyboard, which nothing said here
/// answers. Looked at every few seconds while the switch is on, and when it is turned on.
pub(in crate::tower) async fn your_calls(app: &Arc<App>) {
    if !app.cfg().your_call_all {
        return;
    }
    let waiting: Vec<String> = {
        let inner = app.read();
        let open = inner.open_ids();
        inner.log.iter().filter(|e| open.contains(&e.id) && !e.his && e.agent.is_some() && e.leave.is_none() && e.note.is_none() && e.secret_send.is_none()).map(|e| e.id.clone()).collect()
    };
    for entry in waiting {
        // once each: an answer that did not close it (its agent gone) is not given again and again
        if !YOUR_CALLED.lock().unwrap_or_else(|e| e.into_inner()).insert(entry.clone()) {
            continue;
        }
        log(format!("question {}: left to its agent, as his switch for every question says", short_id(&entry)));
        let said = airband_core::radio::Utterance { text: airband_core::routing::YOUR_CALL.into(), id: config::random_hex(8).into(), re: Some(entry.into()), act: Some(Act::YourCall), ..airband_core::radio::Utterance::default() };
        Box::pin(on_utterance(app, "", airband_core::routing::YOUR_CALL, &said)).await;
    }
}
/// The questions `your_calls` has answered, by their line's id.
static YOUR_CALLED: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

/// What an agent is told for a button that stands for words of the tower's own: nothing for any other.
fn button_words(act: Option<&Act>) -> Option<&'static str> {
    match act {
        Some(Act::YourCall) => Some(airband_core::routing::YOUR_CALL),
        // only one that reached here: an answer to an agent taken over to be answered (`answers_its_own_session`)
        Some(Act::Verdict { allow: true, .. }) => Some(GO_AHEAD),
        Some(Act::Verdict { allow: false, .. }) => Some(DO_NOT),
        _ => None,
    }
}

/// An answer to a request for permission goes back to the harness that asked, not to the agent as a message. The
/// buttons say yes or no outright. Anything else he says to a request for leave is read by a model, and only a
/// plain yes allows it; if his words do not settle it, nothing is decided. `None` when this was not about leave.
/// His answer to a menu read off an agent's screen (`loops::not_taken_in`): his choice picked there, if the screen
/// still shows that menu when he answers (`screen::pick_if_shown`). Words that are none of its choices go nowhere:
/// what it shows takes nothing else.
async fn screen_menu(app: &Arc<App>, text: &str, said: &airband_core::radio::Utterance) -> Option<Reply> {
    let re = said.re.as_ref()?.as_str().to_string();
    let (agent_id, shown, agent) = {
        let inner = app.read();
        let (agent_id, shown) = inner.screen_menus.get(&re)?.clone();
        let agent = inner.find(&agent_id).map(|s| s.agent.clone());
        (agent_id, shown, agent)
    };
    let options = shown.options.clone();
    let Some(screen) = agent.as_ref().and_then(crate::screen::of) else {
        app.change().screen_menus.remove(&re);
        return Some(say(Say::NotRunning.said()));
    };
    let Some(to) = options.iter().position(|o| o.eq_ignore_ascii_case(text.trim())) else {
        return Some(say(format!("Pick one of its choices: {}.", options.join(", "))));
    };
    let picked = tokio::task::spawn_blocking(move || crate::screen::pick_if_shown(&screen, &shown, to)).await.map_err(|e| e.to_string()).and_then(|r| r);
    match picked {
        Ok(false) => {
            let mut inner = app.change();
            inner.screen_menus.remove(&re);
            inner.dismiss(&re);
            inner.tell();
            log(format!("{}: its screen no longer shows the menu he answered; nothing pressed", short_id(&agent_id)));
            Some(say("Its screen has changed since, so nothing was pressed. Check the computer it's on.".into()))
        }
        Ok(true) => {
            let mut inner = app.change();
            inner.screen_menus.remove(&re);
            inner.dismiss(&re);
            if let Some(s) = inner.session(&agent_id) {
                s.waiting = false;
            }
            inner.tell();
            log(format!("{}: his choice picked on its screen", short_id(&agent_id)));
            Some(say(format!("Picked \"{}\" on its screen.", options[to])))
        }
        Err(why) => {
            log(format!("{}: his choice could not be picked on its screen: {why}", short_id(&agent_id)));
            Some(say("That choice couldn't be made on its screen. Check the computer it's on.".into()))
        }
    }
}

async fn leave(app: &Arc<App>, radio: &str, text: &str, said: &airband_core::radio::Utterance) -> Option<Reply> {
    let re = said.re.as_deref();
    let over = || Reply { came: airband_core::radio::Came::RequestOver, ..say(airband_core::radio::rules::REQUEST_OVER.into()) };
    let (verdict, spoken_always) = match permit::asked_leave(app, re) {
        permit::Leave::No => (None, false),
        // an answer to a request that is over answers nothing, and is not passed to the agent as if it did
        permit::Leave::Over => return Some(over()),
        // a button's answer is what it is, and only a button gives one
        permit::Leave::Waiting if matches!(said.act, Some(Act::Verdict { .. })) => match said.act {
            Some(Act::Verdict { allow, always }) => (Some(allow), always),
            _ => (None, false),
        },
        // Plain unambiguous spoken yes/no/always-allow settles in 0 ms without a model call; anything conditional
        // or nuanced goes to the model (given his words alone, never what the asking agent wrote).
        permit::Leave::Waiting => match if matches!(said.act, Some(Act::YourCall)) {
            None
        } else if let Some((allow, always)) = spoken_consent(text) {
            Some((allow, always))
        } else {
            judge::consent(&app.settings, text).await.map(|allow| (allow, false))
        } {
            Some((true, always)) => (Some(true), always),
            // his own words, which are not a yes: they refuse it and go back to the agent as the reason
            Some((false, _)) => (None, false),
            None => return Some(Reply { effect: Some(Box::new(Effect::NeedsYesOrNo)), ..say("That one needs a yes or a no from you.".into()) }),
        },
    };
    // where he answered it, so every radio's line can say so
    let on = permit::client_kind(&app.cfg(), radio);
    if let Some(reply) = permit::answer(app, text, &said.id, re, verdict, spoken_always || matches!(said.act, Some(Act::Verdict { always: true, .. })), &said.picks, on) {
        return Some(reply);
    }
    // a yes or a no to what it asked in its own session, given once it was taken over (take over and answer):
    // that session's prompt went with its terminal, so the answer goes to it as words, in its turn
    if answers_its_own_session(app, re) {
        return None;
    }
    // a yes or a no that answers no request for leave answers nothing
    matches!(said.act, Some(Act::Verdict { .. })).then(over)
}

/// Clear, unconditional spoken yes/no/always-allow to a permission card, handled in 0 ms without calling a model.
fn spoken_consent(text: &str) -> Option<(bool, bool)> {
    let norm: String = text
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '\''))
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join(" ");
    match norm.as_str() {
        "always allow" | "allow always" | "yes always" | "always" => Some((true, true)),
        "yes" | "yeah" | "yep" | "yup" | "allow" | "approve" | "approved" | "go ahead" | "ok" | "okay" | "sure" | "do it" => Some((true, false)),
        "no" | "nope" | "deny" | "denied" | "reject" | "cancel" | "stop" | "don't" | "do not" => Some((false, false)),
        _ => None,
    }
}

/// Whether `re` is a line an agent asked in its own session or at its keyboard (its terminal's prompt, which only
/// an answer there settles) and the tower holds that agent now, or is taking it over: it was taken over to be
/// answered from here. Given while the take-over is under way, the answer waits for it to be over.
fn answers_its_own_session(app: &Arc<App>, re: Option<&str>) -> bool {
    use airband_core::radio::Note;
    let inner = app.read();
    let there = |e: &&Entry| e.own_session || matches!(e.note, Some(Note::AtKeyboard | Note::LeaveAtKeyboard));
    let Some(asked) = re.and_then(|re| inner.log.iter().find(|e| e.id == re)).filter(there) else { return false };
    asked.agent.as_deref().and_then(|a| inner.find(a)).is_some_and(|s| s.agent.deliver == Some(Deliver::Held) || held::being_taken_over(&inner, &s.agent.id))
}

/// What an agent taken over to be answered is told for a yes or a no to what it asked in its terminal.
const GO_AHEAD: &str = "Yes, go ahead.";
const DO_NOT: &str = "No, don't do that.";

/// A new agent: the answer to a launch follow-up question ("Which project?", "What should I call the new
/// project?", "Which should start it?", "What should it do?") asked about an idea just now, or one asked for
/// from a radio's own screen, which names its team by id and needs no reading. `None` when this is not about a
/// new agent.
async fn new_agent(app: &Arc<App>, radio: &str, text: &str, said: &airband_core::radio::Utterance, files: &str, shown_files: &crate::tower::attachments::Described, projects: &[Place]) -> Option<Reply> {
    let from_chat = || FromChat {
        id: said.id.as_str(),
        scope: said.scope.as_deref(),
        pictures: shown_files.pictures.clone(),
        files: shown_files.files.clone(),
    };
    let answers = said.answers.as_ref().map(airband_core::ids::QuestionId::as_str);
    let re = said.re.as_deref();
    // "Your call" on a launch question card: keep the question open instead of leaking the words to an agent.
    if said.act == Some(Act::YourCall) && said.to.is_empty() && app.read().has_launch_question_for(said) {
        return Some(Reply { say: "Pick one of the choices to start it.".into(), listen: true, question: answers.or(re).map(airband_core::ids::QuestionId::new), ..Reply::default() });
    }
    let answers_launch = said.to.is_empty() && matches!(said.act, None | Some(Act::Option { .. }));
    // Answer to "What should it do?": his words become the task and `start` picks up from there.
    let untasked = answers_launch.then(|| app.read().untasked_for_any(radio, answers, re)).flatten();
    if let Some(Unplaced { question, mut idea }) = untasked {
        let task = format!("{}{files}", text.trim());
        if task.is_empty() {
            return Some(Reply { say: launch::what_to_do(idea.project.as_ref().map(|p| p.name.as_str())), listen: true, question: Some(question), ..Reply::default() });
        }
        idea.task = task;
        {
            let mut inner = app.change();
            inner.resolve_untasked_any(&question);
            inner.tell();
        }
        return Some(start(app, radio, text, idea, projects, Some(from_chat())).await);
    }
    // Words of his own (or an option tap on the question card) that answer "Which project?" by its id take the
    // idea; exact project name matches settle in 0 ms without a model, and anything else goes to the model.
    let held_idea = answers_launch.then(|| app.read().unplaced_for_any(radio, answers, re)).flatten();
    if let Some(Unplaced { question, idea }) = held_idea {
        let picked = match projects.iter().find(|p| p.name.eq_ignore_ascii_case(text.trim())).cloned() {
            Some(place) => Ok(Some(place)),
            None => named_project(app, &idea.task, text, projects).await,
        };
        match picked {
            Ok(Some(place)) => {
                log(format!("← radio: {} characters → launch", text.chars().count()));
                // Advance through `start` so an ambiguous launcher asks "Which should start it?" instead of failing.
                let reply = start(app, radio, text, Idea { project: Some(place.clone()), ..idea }, projects, Some(from_chat())).await;
                let launched = matches!(reply.effect.as_deref(), Some(Effect::Launching(_)));
                if launched || reply.question.is_some() {
                    if launched {
                        record_chat_answer(app, text, from_chat(), Some(&place));
                    }
                    let mut inner = app.change();
                    inner.resolve_unplaced_any(&question);
                    inner.tell();
                    return Some(if launched { Reply { came: airband_core::radio::Came::Done, ..reply } } else { reply });
                }
                return Some(Reply { listen: true, question: Some(question.clone()), ..reply });
            }
            Ok(None) => {
                let mut inner = app.change();
                inner.resolve_unplaced_any(&question);
                inner.tell();
            }
            Err(why) => {
                log(format!("which project he named could not be read: {why}"));
                return Some(Reply { say: Say::Unread(Waiting::Project).said(), listen: true, question: Some(question.clone()), ..Reply::default() });
            }
        }
    }
    // the answer to "What should I call the new project?", the same way: the project is made with the name it
    // gives, and the agent started there
    let unnamed = answers_launch.then(|| app.read().unnamed_for_any(radio, answers, re)).flatten();
    if let Some(Unplaced { question, idea }) = unnamed {
        match named_new_project(app, &idea.task, text).await {
            Ok(Some(name)) => {
                let reply = start(app, radio, text, Idea { name: Some(name), ..idea }, projects, Some(from_chat())).await;
                // let go once something came of it; a folder that could not be made leaves it waiting
                if reply.effect.is_some() || reply.question.is_some() {
                    let mut inner = app.change();
                    inner.resolve_unnamed_any(&question);
                    inner.tell();
                    return Some(reply);
                }
                return Some(Reply { listen: true, question: Some(question.clone()), ..reply });
            }
            Ok(None) => {
                let mut inner = app.change();
                inner.resolve_unnamed_any(&question);
                inner.tell();
            }
            Err(why) => {
                log(format!("the name he gave could not be read: {why}"));
                return Some(Reply { say: Say::Unread(Waiting::Name).said(), listen: true, question: Some(question.clone()), ..Reply::default() });
            }
        }
    }
    // the answer to "Which should start it?", the same way (tapping a choice button or naming one settles in 0 ms)
    let unstarted = answers_launch.then(|| app.read().unstarted_for_any(radio, answers, re)).flatten();
    if let Some(Unstarted { question, asked, place, idea, among }) = unstarted {
        let direct = match said.act {
            Some(Act::Option { index }) => among.get(index as usize).filter(|(_, n)| text.trim().is_empty() || n.eq_ignore_ascii_case(text.trim())).map(|(id, _)| id.clone()),
            _ => None,
        }
        .or_else(|| among.iter().find(|(_, n)| n.eq_ignore_ascii_case(text.trim())).map(|(id, _)| id.clone()));
        let picked = match direct {
            Some(chosen) => Ok(Some(chosen)),
            None => named_launcher(app, &asked, text, &among).await,
        };
        match picked {
            Ok(Some(chosen)) => {
                log(format!("← radio: {} characters → launch by {chosen}", text.chars().count()));
                // what he chose is his usual from now on, kept in this computer's settings: he is asked once
                if let Err(why) = app.settings.change(|cfg| cfg.launcher = Some(chosen.clone())) {
                    log(format!("his usual launcher could not be kept: {why}"));
                }
                record_chat_answer(app, text, from_chat(), Some(&place));
                return Some(match launch::launch_by(app, &place, &idea, Some(&chosen), launch::LaunchSource::User).await {
                    Ok(reply) => {
                        let mut inner = app.change();
                        inner.resolve_unstarted_any(&question);
                        inner.tell();
                        Reply { came: airband_core::radio::Came::Done, ..reply }
                    }
                    Err(refused) => Reply { listen: true, question: Some(question.clone()), ..refused },
                });
            }
            Ok(None) => {
                let mut inner = app.change();
                inner.resolve_unstarted_any(&question);
                inner.tell();
            }
            Err(why) => {
                log(format!("which launcher he named could not be read: {why}"));
                return Some(Reply { say: Say::Unread(Waiting::Launcher).said(), listen: true, question: Some(question.clone()), ..Reply::default() });
            }
        }
    }
    let Some(Act::Launch(new)) = &said.act else { return None };
    // the team he picked, by its id, and the folder it works in
    let Some(place) = app.read().team_place(&new.team) else {
        return Some(Reply { undelivered: Some(Box::new(Undelivered::TeamGone)), ..say(Say::TeamOrFolderGone.said()) });
    };
    // the account he picked: its tool switched to it first, and the agent is of that tool
    let tool = match &new.account {
        Some(id) => match accounts::start_as(app, new.tool.as_deref(), id).await {
            Ok(tool) => Some(tool),
            Err(said) => return Some(say(said)),
        },
        None => new.tool.clone(),
    };
    let idea = Idea { tool, project: Some(place), model: new.model.clone().map(Pick::Id), effort: new.effort.clone().map(Pick::Id), task: format!("{}{files}", new.task), settings: new.settings.clone(), ..Idea::default() };
    Some(start(app, radio, text, idea, projects, None).await)
}

/// Who his words are for: the agents he picked on his screen or tagged, the answer to "Who is that for?" asked
/// just now, whoever he last heard for a control, or whoever a model reads them as for. `Err` with what to answer
/// when that settles it some other way (another computer, a new agent, a question back).
#[expect(clippy::result_large_err, clippy::too_many_arguments, reason = "either way it is the answer he is given, made once and handed on whole")]
async fn addressed(app: &Arc<App>, radio: &str, text: &str, said: &airband_core::radio::Utterance, control: Option<Control>, files: String, shown_files: &crate::tower::attachments::Described, projects: &[Place]) -> Result<Addressed, Reply> {
    let (parsed, mut named, roster, names, pending, held) = {
        app.reap();
        let mut inner = app.change();
        // a control carries no words; what it shows in the chat is not for anyone to read
        let parsed = if control.is_some() { airband_core::routing::Parsed { to: Vec::new(), rest: String::new() } } else { parse_utterance(text, &inner.callsigns()) };
        // the agents he picked on his screen, by id; else the ones his tags name
        // A tag of several (`@all`, a team) leaves out agents that work for another: only a tag of that one alone
        // reaches it
        let tagged: Vec<Session> = parsed.to.iter().map(|&i| inner.sessions[i].clone()).collect();
        let tagged = if tagged.len() > 1 { tagged.into_iter().filter(|s| !inner.has_lead(s)).collect() } else { tagged };
        let named: Vec<Session> = if !said.to.is_empty() {
            said.to.iter().filter_map(|id| inner.find(id).cloned()).collect()
        } else if !tagged.is_empty() {
            tagged
        } else if let Some(re) = said.re.as_deref()
            && let Some(owner) = inner.log.iter().find(|e| e.id == re).and_then(|e| e.agent.as_deref())
            && let Some(s) = inner.find(owner)
        {
            vec![s.clone()]
        } else {
            Vec::new()
        };
        // the agents he picked are none of them here: his words are kept for him, as not delivered to them
        if !said.to.is_empty() && named.is_empty() {
            let missed = said.to.iter().map(|id| Missed { agent: id.clone(), why: NotReachable::Gone }).collect();
            return Err(Reply { undelivered: Some(Box::new(Undelivered::Missed { missed })), ..say(Say::NotRunning.said()) });
        }
        if let [one] = named.as_slice() {
            inner.call(radio).focus = Some(one.agent.id.clone());
        }
        // everyone he could be asked among: in the room he said it in, only its agents, and none that works for another
        let room = said.scope.as_deref();
        let asked = |s: &&Session| s.in_room(room) && !inner.has_lead(s);
        let names = inner.sessions.iter().filter(asked).map(|s| inner.called(s).said).collect::<Vec<_>>();
        let everyone = inner.sessions.iter().filter(asked).map(|s| s.agent.id.clone()).collect::<Vec<_>>();
        // only words that answer "Who is that for?" by its id read what it holds; it is let go once settled
        let held = inner.call(radio).asked_for(said.answers.as_ref().map(airband_core::ids::QuestionId::as_str));
        // a question it answers that holds nothing now, and why
        let stale = said.answers.as_ref().filter(|_| held.is_none()).and_then(|q| inner.call(radio).stale(q).map(|why| (q.clone(), why)));
        (parsed, named, inner.roster(), (names, everyone), inner.unheard().count(), (held, stale))
    };
    let (held, stale) = held;
    let (names, everyone) = names;
    let (mut rest, mut files) = (parsed.rest, files);
    // An agent picked, and nothing else, in answer to a "Who is that for?" whose words are no longer held (an
    // earlier answer took them, in the app or from a notification): nothing is sent, and he is told why. The
    // same answer to words still held sends them.
    if let Some((question, why)) = stale
        && control.is_none() && rest.is_empty() && files.is_empty() && !named.is_empty()
    {
        log(format!("← radio: an answer to question {question} it no longer holds words for ({why:?}); nothing sent"));
        return Err(Reply { stale_answer: Some(airband_core::radio::StaleAnswer { question, why }), ..say(Say::Stale(why).said()) });
    }
    // "Who is that for?" was just asked. A tag and nothing else answers it; so do short words of his that name
    // someone (deterministically or via a model). A long brand-new message or a new leading spoken address with
    // body is never swallowed as a failed disambiguation answer: it lets the old question go and routes normally.
    let mut settles = None;
    if let Some(Asked { question, words, files: their_files, group, offered }) = &held {
        let callsigns = app.read().callsigns();
        let is_new_message = rest.split_whitespace().count() > 8
            || airband_core::routing::spoken_address(&rest, &callsigns).is_some_and(|m| !m.only_name);
        if control.is_none() && rest.is_empty() && !named.is_empty() {
            (rest, files) = (words.clone(), their_files.clone());
            settles = Some(question.clone());
        } else if control.is_none() && named.is_empty() && !rest.is_empty() && !is_new_message {
            match named_agents(app, words, &rest, said.scope.as_deref(), group, offered).await {
                Ok(Some(meant)) => {
                    named = meant;
                    (rest, files) = (words.clone(), their_files.clone());
                    settles = Some(question.clone());
                }
                Ok(None) => {}
                Err(why) => {
                    log(format!("who he meant could not be read: {why}"));
                    let ask_ids: Vec<airband_core::ids::AgentId> = if !offered.is_empty() { offered.clone() } else { everyone.iter().take(super::understand::ASKED_AMONG).map(Into::into).collect() };
                    return Err(Reply { ask: ask_ids, say: Say::Unread(Waiting::FirstWords).said(), listen: true, question: Some(question.clone()), ..Reply::default() });
                }
            }
        }
        let became = if settles.is_some() { airband_core::radio::Stale::Sent } else { airband_core::radio::Stale::LetGo };
        let mut inner = app.change();
        inner.call(radio).resolve_asked(question, became);
        // a notification that asked him the same stays in his history; an answer from it now sends nothing
        crate::tower::push::who_for_settled(&mut inner, question);
    }
    // work out who it is for only when there is something to deliver
    let targets: Vec<Session> = if !named.is_empty() {
        named.clone()
    } else if rest.is_empty() && files.is_empty() && !matches!(control, Some(Control::More | Control::Repeat)) {
        Vec::new()
    } else if control.is_some() {
        // "say more" and "repeat" are about whoever he last heard
        let inner = app.read();
        inner.focused(radio).cloned().or((inner.sessions.len() == 1).then(|| inner.sessions[0].clone())).into_iter().collect()
    } else {
        match route(app, radio, &rest, said.re.as_deref(), said.scope.as_deref(), &said.others, projects, said.began_after.as_ref(), &said.recent).await {
            Routed::Sure(t) => t,
            Routed::Elsewhere(other) => {
                log(format!("← radio: {} characters → {}, on another computer", text.chars().count(), short_id(&other.id)));
                return Err(Reply { elsewhere: Some(other.id), ..Reply::default() });
            }
            Routed::New(mut idea) => {
                idea.task.push_str(&files);
                let chat = FromChat { id: said.id.as_str(), scope: said.scope.as_deref(), pictures: shown_files.pictures.clone(), files: shown_files.files.clone() };
                return Err(start(app, radio, text, idea, projects, Some(chat)).await);
            }
            Routed::Ask(options) if options.is_empty() => return Err(nobody_running()),
            Routed::Group(group) => return Err(held_for_group(app, radio, text, said, &rest, &files, &group)),
            Routed::Ask(options) => {
                // held with its files, so they go along when he says who it was for
                let question = new_question();
                let offered: Vec<airband_core::ids::AgentId> = options.iter().map(|s| s.agent.id.as_str().into()).collect();
                app.change().call(radio).ask(Asked { question: question.clone(), words: rest.clone(), files: files.clone(), group: Vec::new(), offered: offered.clone() });
                let names: Vec<String> = { let inner = app.read(); options.iter().map(|s| inner.called(s).said).collect() };
                let more = everyone.len() > options.len();
                log(format!("← radio: {} characters → unsure; asking between {}", text.chars().count(), options.iter().map(|s| short_id(&s.agent.id)).collect::<Vec<_>>().join(", ")));
                // he is asked on his phone as well, when he is not in front of the answer
                crate::tower::push::who_for(app, radio, said.id.as_str(), &question, &rest, &options);
                return Err(Reply { ask: offered, question: Some(question.clone()), ..ask(airband_core::radio::rules::who_for_about(&rest, &names, more)) });
            }
        }
    };
    let targets = if control.is_some() { targets } else {
        let inner = app.read();
        let mut resolved: Vec<Session> = Vec::new();
        for target in targets {
            let target = held::delivery_owner(&inner, &target).cloned().unwrap_or(target);
            if !resolved.iter().any(|s| s.agent.id == target.agent.id) {
                resolved.push(target);
            }
        }
        resolved
    };
    Ok(Addressed { rest, files, named, targets, roster, names, everyone, pending, settles })
}

/// His words read as for several agents he did not call on together outright: nothing goes. They are held with
/// their files, and he is asked whether they go to all of them or to which one, likeliest first.
fn held_for_group(app: &Arc<App>, radio: &str, text: &str, said: &airband_core::radio::Utterance, rest: &str, files: &str, group: &[Session]) -> Reply {
    let question = new_question();
    let ids: Vec<airband_core::ids::AgentId> = group.iter().map(|s| s.agent.id.as_str().into()).collect();
    app.change().call(radio).ask(Asked { question: question.clone(), words: rest.to_string(), files: files.to_string(), group: ids.clone(), offered: ids.clone() });
    log(format!("← radio: {} characters → read as for {} agents, not called on together; held, asking", text.chars().count(), group.len()));
    crate::tower::push::who_for(app, radio, said.id.as_str(), &question, rest, group);
    Reply { ask: ids, ask_all: true, question: Some(question), ..ask(Say::WhoForAll(group.len()).said()) }
}

/// His words were for agents, and none is running here: they are kept for him, as not delivered.
fn nobody_running() -> Reply {
    Reply { undelivered: Some(Box::new(Undelivered::NobodyRunning)), ..say(Say::NobodyRunning.said()) }
}

/// Agents for the log: by the start of each id, never by what they are called.
fn ids_of(agents: &[Session]) -> String {
    list(&agents.iter().map(|s| short_id(&s.agent.id).to_string()).collect::<Vec<_>>())
}

/// The one agent a control that reads one agent's line is for: none, or several, is said back to him.
fn one_named(targets: &[Session]) -> Result<&Session, String> {
    match targets {
        [] => Err(Say::NothingToRepeat.said()),
        [one] => Ok(one),
        _ => Err("Say which one: more than one agent is named.".into()),
    }
}

/// A control button: the status, skip, hold, go on, or say more or again of whoever he last heard. A poke has
/// become an ordinary message before this.
async fn controlled(app: &Arc<App>, radio: &str, control: Control, to: &Addressed) -> Reply {
    match control {
        Control::Status => say(to.roster.clone()),
        Control::Skip => say(String::new()),
        Control::Hold => {
            app.change().call(radio).held = true;
            say("Standing by.".into())
        }
        Control::Resume => {
            app.change().call(radio).held = false;
            app.kick.notify_one();
            let pending = to.pending;
            say(if pending > 0 { format!("Go ahead. {pending} waiting.") } else { "Go ahead. Nothing waiting.".into() })
        }
        c @ (Control::More | Control::Repeat) => {
            // one agent's last line: with several named, which one is not picked by the order they were named in
            let one = match one_named(&to.targets) {
                Ok(one) => one,
                Err(why) => return say(why),
            };
            let last = Some(one).and_then(|s| s.last_heard.clone().map(|l| (s.clone(), l))).and_then(|(s, id)| app.read().log.iter().find(|e| e.id == id).map(|e| (s, id, e.line())));
            let Some((s, last, said)) = last else { return say(Say::NothingToRepeat.said()) };
            let body = match c {
                Control::Repeat => said,
                _ => match detail_of(app, &last).await {
                    Some(more) => more,
                    None => return say("That message is no longer here.".into()),
                },
            };
            app.change().call(radio).focus = Some(s.agent.id.clone());
            ask(format!("{}. {body}", airband_core::prose::capital(&app.read().called(&s).said)))
        }
        Control::Poke => say(String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::ids::QuestionId;

    #[test]
    fn say_more_with_several_agents_named_asks_which_and_never_takes_the_first() {
        let one = |id: &str| Session::new(airband_core::agent::Agent { id: id.into(), ..crate::adapters::agent_with("", "t") }, airband_core::routing::Callsign { project: "shop".into(), number: id.into(), named: false, with_team: false }, TeamId::new("/shop"));
        assert!(one_named(&[]).is_err());
        assert_eq!(one_named(&[one("a")]).map(|s| s.agent.id.clone()), Ok("a".into()));
        assert!(one_named(&[one("a"), one("b")]).is_err());
    }

    #[tokio::test]
    async fn repeat_of_a_line_with_no_short_version_says_its_words() {
        let app = crate::tower::http::tests::app("repeat");
        let s = {
            let mut inner = app.change();
            let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
            let _ = inner.check_in(&a);
            inner.log.push(Entry { id: "l1".into(), agent: Some("a".into()), full: "The deploy is done.".into(), ..Entry::default() });
            let s = inner.session("a").unwrap();
            s.last_heard = Some("l1".into());
            s.clone()
        };
        let to = Addressed { rest: String::new(), files: String::new(), named: Vec::new(), targets: vec![s], roster: String::new(), names: Vec::new(), everyone: Vec::new(), pending: 0, settles: None };
        let reply = controlled(&app, "radio", Control::Repeat, &to).await;
        assert!(reply.say.ends_with("The deploy is done."), "{}", reply.say);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_poke_shows_in_the_chat_as_the_radio_put_it_and_the_agents_are_told_to_keep_going() {
        let ways = Arc::new(crate::tower::edges::deliver::FakeWays::default());
        let app = crate::tower::http::tests::app_on("poked", serde_json::json!({}), Arc::new(crate::tower::edges::procs::FakeProcs::ending_after(Some(0))), Some(ways.clone()));
        {
            let mut inner = app.change();
            let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(airband_core::agent::Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with("a", "test") };
            inner.check_in(&a).unwrap();
            let s = inner.find("a").unwrap().clone();
            inner.record(Entry::said("m1".into(), &s, Some(Kind::Stalled), "Two done. I'll do the third next.".into()));
            inner.session("a").unwrap().waiting = true;
        }
        let poke = Some(airband_core::radio::Act::Control { control: Control::Poke });
        let said = airband_core::radio::Utterance { text: airband_core::routing::KEEP_GOING.into(), id: "u1".into(), label: Some("Poked shop".into()), act: poke.clone(), ..Default::default() };
        let reply = on_utterance(&app, "radio", airband_core::routing::KEEP_GOING, &said).await;
        assert_eq!(reply.effect.as_deref(), Some(&Effect::Sent { to: vec!["a".into()] }));
        let line = app.read().entry("u1").map(|e| e.line());
        assert_eq!(line.as_deref(), Some("Poked shop"), "his line is not the radio's");

        // An explicitly named poke still reaches that agent even when it is idle (not classified as stalled).
        {
            let mut inner = app.change();
            let s = inner.find("a").unwrap().clone();
            inner.record(Entry::said("m2".into(), &s, Some(Kind::Report), "Finished step one.".into()));
            inner.session("a").unwrap().waiting = true;
        }
        let group = airband_core::radio::Utterance { text: airband_core::routing::KEEP_GOING.into(), id: "u2".into(), act: poke.clone(), ..Default::default() };
        assert_eq!(on_utterance(&app, "radio", airband_core::routing::KEEP_GOING, &group).await.effect.as_deref(), Some(&Effect::NobodyStopped));
        let named = airband_core::radio::Utterance { text: airband_core::routing::KEEP_GOING.into(), id: "u3".into(), to: vec!["a".into()], label: Some("Poked shop".into()), act: poke, ..Default::default() };
        let reply = on_utterance(&app, "radio", airband_core::routing::KEEP_GOING, &named).await;
        assert_eq!(reply.effect.as_deref(), Some(&Effect::Sent { to: vec!["a".into()] }));
    }

    /// His words reach an agent waiting between turns and nothing is heard from it: something on its screen
    /// holds it, and he is told so once, in a line that waits on him. One heard from after is let be.
    #[tokio::test(flavor = "current_thread")]
    async fn an_agent_that_does_not_take_in_his_words_is_said_to_be_held_by_its_screen_once() {
        let ways = Arc::new(crate::tower::edges::deliver::FakeWays::default());
        let app = crate::tower::http::tests::app_on("not-taken-in", serde_json::json!({}), Arc::new(crate::tower::edges::procs::FakeProcs::ending_after(Some(0))), Some(ways.clone()));
        for id in ["a", "b"] {
            let mut inner = app.change();
            let a = airband_core::agent::Agent { cwd: Some(format!("/x/{id}")), deliver: Some(airband_core::agent::Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with(id, "test") };
            inner.check_in(&a).unwrap();
            let s = inner.session(id).unwrap();
            (s.waiting, s.hooked) = (true, true);
        }
        let said = airband_core::radio::Utterance { text: "go on".into(), id: "u1".into(), to: vec!["a".into(), "b".into()], ..Default::default() };
        on_utterance(&app, "radio", "go on", &said).await;
        let handed = app.read().find("a").unwrap().handed_at;
        assert!(handed > 0, "handed to it while it waited");
        // not long enough yet
        crate::tower::loops::not_taken_in(&app).await;
        assert!(!app.read().log.iter().any(|e| e.full == crate::tower::loops::NOT_TAKEN_IN));
        // b was heard from; a was not, and the time is up
        {
            let mut inner = app.change();
            for id in ["a", "b"] {
                inner.session(id).unwrap().handed_at = handed - 60_000;
            }
            inner.session("b").unwrap().active_at = handed;
        }
        crate::tower::loops::not_taken_in(&app).await;
        let told: Vec<(Option<String>, Option<Kind>)> = app.read().log.iter().filter(|e| e.full == crate::tower::loops::NOT_TAKEN_IN).map(|e| (e.agent.clone(), e.kind)).collect();
        assert_eq!(told, [(Some("a".to_string()), Some(Kind::Stalled))]);
        let state = { let inner = app.read(); let open = inner.open_ids(); inner.state_of(inner.find("a").unwrap(), &open) };
        assert_eq!(state, AgentState::Stalled);
        // said once
        crate::tower::loops::not_taken_in(&app).await;
        assert_eq!(app.read().log.iter().filter(|e| e.full == crate::tower::loops::NOT_TAKEN_IN).count(), 1);
    }

    /// A turn that fails leaves a menu on the agent's screen, here a tmux pane: he is put the menu with its
    /// choices, and his tap picks his choice there. Left out where tmux is not installed.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_menu_left_on_its_screen_after_a_failed_turn_is_put_to_him_and_his_pick_made_there() {
        let Some(pane) = crate::screen::tmux_menu::Pane::start("tower") else { return };
        let app = crate::tower::http::tests::app("screen-menu");
        {
            let mut inner = app.change();
            let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(airband_core::agent::Deliver::Keys { terminal: "tmux".into(), pane: pane.name.clone() }), ..crate::adapters::agent_with("a", "test") };
            inner.check_in(&a).unwrap();
        }
        let agent = app.read().find("a").unwrap().agent.clone();
        crate::tower::intake::on_event(&app, airband_core::agent::AgentEvent::new(agent, airband_core::agent::Event::Stopped { why: Some("limit".into()), ended: Some(airband_core::agent::TurnEnded::Failed), failure: None, resets: None })).unwrap();
        // looked at once its tool has had a moment to draw it
        app.change().session("a").unwrap().look_at_screen = 1;
        let mut line = None;
        for _ in 0..50 {
            crate::tower::loops::screens_looked_at(&app).await;
            line = app.read().log.iter().find(|e| e.full.starts_with("Waiting on its screen")).map(|e| (e.id.clone(), e.full.clone(), e.options.clone()));
            if line.is_some() {
                break;
            }
            app.change().session("a").unwrap().look_at_screen = 1;
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let (id, full, options) = line.expect("the menu put to him");
        assert_eq!(full, "Waiting on its screen: You have hit your limit");
        assert_eq!(options, ["Stop and wait", "Switch to extra usage", "Upgrade"]);
        let said = airband_core::radio::Utterance { text: "Switch to extra usage".into(), id: "u1".into(), re: Some(airband_core::ids::MessageId::new(id)), ..Default::default() };
        let reply = on_utterance(&app, "radio", "Switch to extra usage", &said).await;
        assert_eq!(reply.say, "Picked \"Switch to extra usage\" on its screen.");
        assert_eq!(pane.picked().as_deref(), Some("Switch to extra usage"));
    }

    #[tokio::test]
    async fn an_agent_found_gone_while_he_speaks_is_let_go_for_good_and_the_radios_told() {
        let app = crate::tower::http::tests::app("reaped");
        {
            let mut inner = app.change();
            let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), pid: Some(i32::MAX as u32), ..crate::adapters::agent_with("a", "test") };
            inner.check_in(&a).unwrap();
        }
        app.flush();
        assert_eq!(app.store.load(10).unwrap().0.sessions.len(), 1);
        let _ = addressed(&app, "radio", "hello", &airband_core::radio::Utterance { text: "hello".into(), ..Default::default() }, None, String::new(), &Default::default(), &[]).await;
        assert!(app.read().sessions.is_empty());
        app.flush();
        assert!(app.store.load(10).unwrap().0.sessions.is_empty(), "written down as gone");
    }

    /// What the tower answered and logged while he said `words` to it, with these agents checked in.
    async fn logged_saying(app: &Arc<App>, agents: &[&str], words: &str, others: Vec<airband_core::radio::Other>) -> (Reply, Vec<String>) {
        {
            let mut inner = app.change();
            for id in agents {
                let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with(*id, "test") };
                inner.check_in(&a).unwrap();
            }
        }
        crate::tower::logged::take();
        let reply = on_utterance(app, "radio", words, &airband_core::radio::Utterance { text: words.into(), id: "u1".into(), others, ..Default::default() }).await;
        (reply, crate::tower::logged::take())
    }

    #[tokio::test(flavor = "current_thread")]
    async fn his_words_are_never_written_in_the_log() {
        let words = "please ship the secret plan";
        let unlogged = |lines: &[String]| !lines.is_empty() && lines.iter().all(|l| !l.contains("secret plan"));
        // for the one agent there is
        let (reply, lines) = logged_saying(&crate::tower::http::tests::app("words-unlogged"), &["a"], words, Vec::new()).await;
        assert!(reply.undelivered.is_some(), "it has no way in");
        assert!(unlogged(&lines), "{lines:?}");
        // unsure, with two agents and no model: he is asked which
        let (reply, lines) = logged_saying(&crate::tower::http::tests::app("words-unlogged-ask"), &["a", "b"], words, Vec::new()).await;
        assert!(!reply.ask.is_empty() && unlogged(&lines), "{lines:?}");
        // for an agent on another computer, as a reader of his own says
        #[cfg(unix)]
        {
            let reader = serde_json::json!({ "summarizer": { "kind": "command", "offer": "own", "argv": ["sh", "-c", "cat >/dev/null; echo '{\"to\":[2],\"all\":false,\"sure\":true,\"new\":null}'"] } });
            let other = airband_core::radio::Other { id: "far".into(), callsign: "far one".into(), group: "far".into(), team: airband_core::ids::TeamId::new("/far"), badge: String::new(), said: String::new(), ago: 0 };
            let (reply, lines) = logged_saying(&crate::tower::http::tests::app_with("words-unlogged-far", reader), &["a"], words, vec![other]).await;
            assert!(reply.elsewhere.is_some() && unlogged(&lines), "{lines:?}");
        }
    }

    /// With no model to read his words, they go to the one agent here only when nothing else could be meant: an
    /// agent on another of his computers could be, so he is asked.
    #[tokio::test(flavor = "current_thread")]
    async fn with_no_model_his_words_wait_for_him_when_another_computer_has_agents() {
        let said = |app: &Arc<App>, others: Vec<airband_core::radio::Other>| {
            {
                let mut inner = app.change();
                let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
                inner.check_in(&a).unwrap();
            }
            let app = app.clone();
            async move { on_utterance(&app, "radio", "ship it", &airband_core::radio::Utterance { text: "ship it".into(), id: "u1".into(), others, ..Default::default() }).await }
        };
        let other = airband_core::radio::Other { id: "far".into(), callsign: "far one".into(), group: "far".into(), team: airband_core::ids::TeamId::new("/far"), badge: String::new(), said: String::new(), ago: 0 };
        let reply = said(&crate::tower::http::tests::app("unread-far"), vec![other]).await;
        assert_eq!((reply.ask.as_slice(), reply.listen, reply.undelivered), ([airband_core::ids::AgentId::from("a")].as_slice(), true, None), "he is asked");
        // with nobody elsewhere, the one agent here is all they can be for (and it has no way in)
        let reply = said(&crate::tower::http::tests::app("unread-near"), Vec::new()).await;
        assert_eq!(reply.undelivered.as_deref(), Some(&Undelivered::Missed { missed: vec![Missed { agent: "a".into(), why: NotReachable::NoWayIn }] }));
    }

    /// Words handed over part way when the tower stopped: he is told who they reached by what each is called
    /// now, and each they were for and did not reach is said by id with why, never taken as sent.
    #[test]
    fn words_handed_over_part_way_before_a_restart_say_who_they_did_not_reach() {
        let app = crate::tower::http::tests::app("after-stopping");
        {
            let mut inner = app.change();
            for id in ["a", "b"] {
                inner.check_in(&airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with(id, "test") }).unwrap();
            }
        }
        let handed = store::Handed {
            intended: Some(vec![("a".into(), "old a".into()), ("b".into(), "old b".into()), ("c".into(), "garden one".into())]),
            reached: vec![(Some("a".into()), "old a".into())],
            failed: vec!["b".into()],
        };
        let reply = after_stopping(&app, &handed);
        assert_eq!(reply.say, "Sent to shop one. Could not reach shop two and garden one.");
        assert!(reply.came != airband_core::radio::Came::Done);
        assert_eq!(reply.undelivered.as_deref(), Some(&Undelivered::Missed { missed: vec![Missed { agent: "b".into(), why: NotReachable::Failed }, Missed { agent: "c".into(), why: NotReachable::Untold }] }));
        // everyone it was for: it went
        let all = store::Handed { intended: Some(vec![("a".into(), "old a".into())]), reached: vec![(Some("a".into()), "old a".into())], failed: Vec::new() };
        let reply = after_stopping(&app, &all);
        assert_eq!((reply.say.as_str(), (reply.came == airband_core::radio::Came::Done), reply.undelivered), ("Sent to shop one.", true, None));
    }

    #[tokio::test]
    async fn saved_queue_does_not_report_delivery_to_a_busy_holder() {
        let ways = Arc::new(crate::tower::edges::deliver::FakeWays::default());
        let app = crate::tower::http::tests::app_on("receipt-phone", serde_json::json!({}), Arc::new(crate::tower::edges::procs::FakeProcs::ending_after(Some(0))), Some(ways.clone()));
        let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(airband_core::agent::Deliver::Held), ..crate::adapters::agent_with("a", "test") };
        app.change().check_in(&a).unwrap();
        let u = airband_core::radio::Utterance { text: "check the result".into(), id: "phone1".into(), to: vec!["a".into()], ..Default::default() };
        let reply = on_utterance(&app, "radio", &u.text, &u).await;
        assert_eq!(reply.came, airband_core::radio::Came::Told);
        assert!(reply.effect.is_none());
        assert!(ways.0.lock().unwrap().is_empty());
        let inner = app.read();
        assert_eq!(inner.entry("phone1").unwrap().held, Some(Held::Queued));
        assert!(inner.entry("phone1").unwrap().seen.is_none());
        drop(inner);
        let ok: i64 = app.store.hold().query_row("select count(*) from deliveries where ok = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(ok, 0);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn what_reached_agents_says_which_by_their_ids() {
        let ways = Arc::new(crate::tower::edges::deliver::FakeWays::default());
        let app = crate::tower::http::tests::app_on("sent-to", serde_json::json!({}), Arc::new(crate::tower::edges::procs::FakeProcs::ending_after(Some(0))), Some(ways.clone()));
        {
            let mut inner = app.change();
            let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(airband_core::agent::Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with("a", "test") };
            inner.check_in(&a).unwrap();
        }
        let said = airband_core::radio::Utterance { text: "ship it".into(), id: "u1".into(), to: vec!["a".into()], ..Default::default() };
        let reply = on_utterance(&app, "radio", "ship it", &said).await;
        assert_eq!(reply.effect.as_deref(), Some(&Effect::Sent { to: vec!["a".into()] }));
        assert_eq!(ways.0.lock().unwrap().len(), 1);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn his_agents_names_are_never_written_in_the_log() {
        // an agent named for its folder, that cannot be reached, and then is found gone
        let app = crate::tower::http::tests::app("names-unlogged");
        {
            let mut inner = app.change();
            let a = airband_core::agent::Agent { cwd: Some("/x/billing-refunds".into()), ..crate::adapters::agent_with("a", "test") };
            inner.check_in(&a).unwrap();
        }
        crate::tower::logged::take();
        let _ = on_utterance(&app, "radio", "hello", &airband_core::radio::Utterance { text: "hello".into(), id: "u1".into(), ..Default::default() }).await;
        {
            let mut inner = app.change();
            let gone = airband_core::agent::Agent { cwd: Some("/x/billing-refunds".into()), pid: Some(i32::MAX as u32), ..crate::adapters::agent_with("b", "test") };
            inner.check_in(&gone).unwrap();
            let looked = Looked::now(&inner);
            inner.reap(&looked);
        }
        let lines = crate::tower::logged::take();
        assert!(app.read().sessions.iter().all(|s| s.agent.id != "b"), "it was found gone");
        assert!(!lines.is_empty() && lines.iter().all(|l| !l.contains("billing") && !l.contains("refunds")), "{lines:?}");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn words_for_an_agent_with_no_way_in_are_refused_by_kind_and_the_log_says_so_by_id() {
        let app = crate::tower::http::tests::app("no-way-in");
        {
            let mut inner = app.change();
            let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("c02ccdbf-1", "test") };
            inner.check_in(&a).unwrap();
        }
        crate::tower::logged::take();
        let said = airband_core::radio::Utterance { text: "fifteen letters".into(), id: "u1".into(), to: vec!["c02ccdbf-1".into()], ..Default::default() };
        let reply = on_utterance(&app, "radio", "fifteen letters", &said).await;
        assert_eq!(reply.undelivered.as_deref(), Some(&Undelivered::Missed { missed: vec![Missed { agent: "c02ccdbf-1".into(), why: NotReachable::NoWayIn }] }));
        assert!(reply.came != airband_core::radio::Came::Done);
        let lines = crate::tower::logged::take();
        // no line reads as if it went: the one about it says it was not delivered, by id and kind
        assert!(lines.iter().all(|l| !l.contains("passed on") && !l.contains("None")), "{lines:?}");
        assert!(lines.iter().any(|l| l == "not delivered: c02ccdbf (NoWayIn)"), "{lines:?}");
        // and the chat has no line of his for it: nothing reached anyone
        assert!(app.read().log.iter().all(|e| !e.his));
        // the roster says so before he types, and that this computer cannot take it over (no launcher holds its tool)
        assert_eq!(app.read().roster_entries(&Default::default())[0].reach, Reach::NoWayIn { take_over: false });
    }

    #[tokio::test(flavor = "current_thread")]
    async fn words_for_agents_that_are_gone_or_for_nobody_are_refused_by_kind() {
        let app = crate::tower::http::tests::app("gone-or-nobody");
        // nobody is running
        let reply = on_utterance(&app, "radio", "hello", &airband_core::radio::Utterance { text: "hello".into(), id: "u1".into(), ..Default::default() }).await;
        assert_eq!(reply.undelivered.as_deref(), Some(&Undelivered::NobodyRunning));
        // the agent he picked has gone
        let reply = on_utterance(&app, "radio", "hello", &airband_core::radio::Utterance { text: "hello".into(), id: "u2".into(), to: vec!["gone".into()], ..Default::default() }).await;
        assert_eq!(reply.undelivered.as_deref(), Some(&Undelivered::Missed { missed: vec![Missed { agent: "gone".into(), why: NotReachable::Gone }] }));
        // files that had not arrived
        let reply = on_utterance(&app, "radio", "hello", &airband_core::radio::Utterance { text: "hello".into(), id: "u3".into(), attachments: vec!["never-sent".into()], ..Default::default() }).await;
        assert_eq!(reply.undelivered.as_deref(), Some(&Undelivered::Files));
    }

    #[test]
    fn an_agent_with_a_way_in_reaches_and_one_without_can_be_taken_over_only_where_a_launcher_carries_its_tool() {
        let app = crate::tower::http::tests::app("reach");
        let mut inner = app.change();
        let open = airband_core::agent::Agent { cwd: Some("/x/shop".into()), pid: Some(std::process::id()), deliver: Some(Deliver::Socket { path: "/tmp/x.sock".into(), token: None, replies: None }), ..crate::adapters::agent_with("a", "test") };
        let shut = airband_core::agent::Agent { cwd: Some("/x/shop".into()), pid: Some(std::process::id()), ..crate::adapters::agent_with("b", "test") };
        let no_pid = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("c", "test") };
        for a in [&open, &shut, &no_pid] {
            inner.check_in(a).unwrap();
        }
        fn reach(inner: &Inner, carried: &[String]) -> Vec<(String, Reach)> {
            inner.roster_entries(&crate::tower::held::Holding { carried: carried.to_vec(), ..Default::default() }).into_iter().map(|r| (r.id.into_string(), r.reach)).collect()
        }
        assert_eq!(reach(&inner, &["test".into()]), [("a".into(), Reach::Reaches), ("b".into(), Reach::NoWayIn { take_over: true }), ("c".into(), Reach::NoWayIn { take_over: false })]);
        assert_eq!(reach(&inner, &[])[1], ("b".into(), Reach::NoWayIn { take_over: false }));
        // a later report that cannot see its way in does not take it away
        inner.check_in(&airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") }).unwrap();
        assert_eq!(reach(&inner, &[])[0], ("a".into(), Reach::Reaches));
    }

    /// An agent that works for another (a worker in memory) is reached only by his pick of it: never by a guess,
    /// a tag of its whole team, or "Who is that for?", which does not offer it.
    #[tokio::test(flavor = "current_thread")]
    async fn an_agent_that_works_for_another_is_reached_only_when_he_picks_it() {
        // no model answers: he is asked among those it could be
        let reader = serde_json::json!({ "summarizer": { "kind": "command", "offer": "own", "argv": ["airband-test-no-such-reader"] } });
        let ways = Arc::new(crate::tower::edges::deliver::FakeWays::default());
        let app = crate::tower::http::tests::app_on("route-worker", reader, Arc::new(crate::tower::edges::procs::SystemProcs), Some(ways.clone()));
        {
            let mut inner = app.change();
            for id in ["a", "b", "c"] {
                let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(airband_core::agent::Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with(id, "test") };
                inner.check_in(&a).unwrap();
            }
            inner.reporting.insert("c".into(), crate::tower::state::Reporting { worker: "checker".into(), lead: "shops lead".into() });
        }
        let reached = || ways.0.lock().unwrap().drain(..).map(|(a, _)| a).collect::<Vec<_>>();
        let said = |text: &str, id: &str, to: &[&str]| airband_core::radio::Utterance { text: text.into(), id: id.into(), to: to.iter().map(|&a| a.into()).collect(), ..Default::default() };
        let reply = on_utterance(&app, "radio", "keep going", &said("keep going", "u1", &[])).await;
        assert_eq!(reply.ask, vec![airband_core::ids::AgentId::from("a"), "b".into()], "{}", reply.say);
        assert!(reached().is_empty());
        let reply = on_utterance(&app, "radio", "@shop keep going", &said("@shop keep going", "u2", &[])).await;
        assert_eq!(reached(), ["a", "b"], "{}", reply.say);
        let reply = on_utterance(&app, "radio", "check the prices", &said("check the prices", "u3", &["c"])).await;
        assert_eq!(reached(), ["c"], "{}", reply.say);
    }

    /// Three agents with ways in, a, b and c in that order, and a routing model that answers `answer` (its typed
    /// output, as it would fill it) whatever he says. What he was answered, and what reached whom.
    #[cfg(unix)]
    async fn routed_by(name: &str, answer: &str) -> (Arc<App>, Reply, Vec<(String, String)>) {
        let reader = serde_json::json!({ "summarizer": { "kind": "command", "offer": "own", "argv": ["sh", "-c", format!("cat >/dev/null; echo '{answer}'")] } });
        let ways = Arc::new(crate::tower::edges::deliver::FakeWays::default());
        let app = crate::tower::http::tests::app_on(name, reader, Arc::new(crate::tower::edges::procs::SystemProcs), Some(ways.clone()));
        {
            let mut inner = app.change();
            for id in ["a", "b", "c"] {
                let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(airband_core::agent::Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with(id, "test") };
                inner.check_in(&a).unwrap();
            }
        }
        let reply = on_utterance(&app, "radio", "keep them under biking", &airband_core::radio::Utterance { text: "keep them under biking".into(), id: "u1".into(), ..Default::default() }).await;
        let reached = ways.0.lock().unwrap().clone();
        (app, reply, reached)
    }

    #[cfg(unix)]
    fn ids(of: &[&str]) -> Vec<airband_core::ids::AgentId> {
        of.iter().map(|&id| id.into()).collect()
    }

    /// Read as for several agents he did not call on together: nothing goes, his words are held, and he is
    /// asked whether they go to all of them or to which one.
    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn words_read_as_for_several_he_did_not_call_on_together_are_held_and_he_is_asked() {
        for (name, answer, meant) in [
            ("group-several", r#"{"to":[3,1],"all":false,"sure":true,"outright":false,"new":null}"#, &["a", "c"][..]),
            ("group-all", r#"{"to":[],"all":true,"sure":true,"outright":false,"new":null}"#, &["a", "b", "c"][..]),
            // an answer that leaves it out has not said he called on them: he is asked
            ("group-unsaid", r#"{"to":[1,2],"all":false,"sure":true,"new":null}"#, &["a", "b"][..]),
        ] {
            let (app, reply, reached) = routed_by(name, answer).await;
            assert!(reached.is_empty(), "{name}: nothing goes before he says: {reached:?}");
            assert_eq!((reply.ask.clone(), reply.ask_all, reply.effect.is_none(), reply.listen), (ids(meant), true, true, true), "{name}: {}", reply.say);
            assert_eq!(reply.say, format!("Send to all {}, or which one?", meant.len()));
            let question = reply.question.clone().expect("he is asked, under a question of its own");
            let held = app.change().call("radio").asked_for(Some(question.as_str())).expect("his words are held");
            assert_eq!(held.group, ids(meant), "{name}");
            // "Send to all" from his phone: his words go to every one of them
            let to: Vec<airband_core::ids::AgentId> = ids(meant);
            let all = airband_core::radio::Utterance { id: "u2".into(), to, answers: Some(question.clone()), ..Default::default() };
            let sent = on_utterance(&app, "radio", "", &all).await;
            assert_eq!(sent.effect.as_deref(), Some(&Effect::Sent { to: meant.iter().map(|s| s.to_string()).collect() }), "{name}: {}", sent.say);
            assert_eq!(sent.settles.as_ref(), Some(&question));
        }
    }

    /// He called on several outright (everyone, or a team by name), as the model's typed answer says: they go to
    /// all of them at once, with nothing asked.
    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn words_he_addressed_to_everyone_or_a_team_outright_go_to_all_of_them() {
        for (name, answer) in [
            ("outright-all", r#"{"to":[],"all":true,"sure":true,"outright":true,"new":null}"#),
            ("outright-team", r#"{"to":[1,2,3],"all":false,"sure":true,"outright":true,"new":null}"#),
        ] {
            let (_, reply, reached) = routed_by(name, answer).await;
            assert_eq!(reply.effect.as_deref(), Some(&Effect::Sent { to: vec!["a".into(), "b".into(), "c".into()] }), "{name}: {}", reply.say);
            assert!(reply.ask.is_empty() && !reply.ask_all && reply.question.is_none());
            assert_eq!(reached.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        }
    }

    /// Read as for one agent: it goes to it, as it always has, whatever the model says of calling on several.
    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn words_read_as_for_one_agent_go_to_it() {
        for (name, answer) in [
            ("one-agent", r#"{"to":[2],"all":false,"sure":true,"outright":false,"new":null}"#),
            ("one-agent-unsaid", r#"{"to":[2],"all":false,"sure":true,"new":null}"#),
        ] {
            let (_, reply, reached) = routed_by(name, answer).await;
            assert_eq!(reply.effect.as_deref(), Some(&Effect::Sent { to: vec!["b".into()] }), "{name}: {}", reply.say);
            assert!(reply.ask.is_empty() && !reply.ask_all);
            assert_eq!(reached.len(), 1);
        }
    }

    // Check-ins and reports can land in the same millisecond. Give the reports
    // distinct times so the order of recent activity is always c, b, a.
    #[cfg(unix)]
    fn recent_reports(inner: &mut Inner) {
        let now = airband_core::clock::now_ms();
        for session in &mut inner.sessions {
            session.active_at = now - 2000;
        }
        for (id, by, said, at) in [("m-b", "b", "The refund page is ready. Ship it?", now - 1000), ("m-c", "c", "Biking route imported.", now)] {
            let s = inner.find(by).unwrap();
            inner.record_at(Entry::said(id.into(), s, Some(Kind::Report), said.into()), at);
        }
    }

    /// Agents a, b and c with ways in, in that order. Before he began, b wrote him; c wrote while he was writing.
    /// A routing model that answers `answer` (its typed output; none: no model at all). What he was answered
    /// when his words came with `began` (the message he began after, by id, and its agent), what reached whom, and
    /// the question the model was put.
    #[cfg(unix)]
    async fn began_after(name: &str, answer: Option<&str>, began: Option<(&str, &str)>) -> (Reply, Vec<(String, String)>, String) {
        let asked = std::env::temp_dir().join(format!("airband-{name}-{}.txt", crate::config::random_hex(6)));
        let reader = match answer {
            Some(answer) => serde_json::json!({ "summarizer": { "kind": "command", "offer": "own", "argv": ["sh", "-c", format!("cat > '{}'; echo '{answer}'", asked.display())] } }),
            None => serde_json::json!({}),
        };
        let ways = Arc::new(crate::tower::edges::deliver::FakeWays::default());
        let app = crate::tower::http::tests::app_on(name, reader, Arc::new(crate::tower::edges::procs::SystemProcs), Some(ways.clone()));
        {
            let mut inner = app.change();
            for id in ["a", "b", "c"] {
                let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(airband_core::agent::Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with(id, "test") };
                inner.check_in(&a).unwrap();
            }
            recent_reports(&mut inner);
        }
        let began_after = began.map(|(message, agent)| airband_core::radio::BeganAfter { message: message.into(), agent: agent.into() });
        let said = airband_core::radio::Utterance { text: "yes go ahead".into(), id: "u1".into(), began_after, ..Default::default() };
        let reply = on_utterance(&app, "radio", "yes go ahead", &said).await;
        let reached = ways.0.lock().unwrap().clone();
        let question = std::fs::read_to_string(&asked).unwrap_or_default();
        let _ = std::fs::remove_file(&asked);
        (reply, reached, question)
    }

    #[cfg(unix)]
    fn sent_to(reply: &Reply) -> Option<Vec<String>> {
        match reply.effect.as_deref() {
            Some(Effect::Sent { to }) => Some(to.clone()),
            _ => None,
        }
    }

    /// The agent whose message to him was the newest when he began is shown to the model first, marked so, with
    /// that message, though another wrote since; and the model is asked whether his words point away from it.
    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn the_model_is_shown_first_the_agent_he_began_his_words_after_with_its_message() {
        let answer = r#"{"to":[1],"all":false,"sure":true,"outright":false,"not_for_marked":false,"new":null}"#;
        let (_, _, question) = began_after("began-scene", Some(answer), Some(("m-b", "b"))).await;
        let first = question.lines().find(|l| l.starts_with("1. ")).expect("a numbered list");
        assert!(first.contains("; wrote to the user last before the user began this message;") && first.ends_with(": The refund page is ready. Ship it?"), "{first}");
        assert_eq!(question.matches("wrote to the user last before the user began this message").count(), 2, "its line, and the rule that reads it: {question}");
        assert!(question.contains(r#""not_for_marked":true or false"#));
        // without it, nobody is marked, and the agent that spoke last is listed first as before
        let (_, _, question) = began_after("began-scene-none", Some(answer), None).await;
        let first = question.lines().find(|l| l.starts_with("1. ")).expect("a numbered list");
        assert!(first.ends_with(": Biking route imported.") && !question.contains("wrote to the user last before"), "{first}");
        assert!(question.contains(r#""not_for_marked": false: no agent is marked."#));
    }

    /// What the model answers is what is done: sure of another agent, it goes there; not sure, with nothing
    /// pointing away from the agent he began after, it goes to that one rather than asking him; pointing away,
    /// or read as for several, he is asked as before.
    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn the_models_typed_answer_decides_and_an_unsure_one_leans_towards_what_he_began_after() {
        let ids = |of: &[&str]| of.iter().map(|&id| airband_core::ids::AgentId::from(id)).collect::<Vec<_>>();
        // listed: 1 b (marked), 2 c, 3 a
        let sure_other = r#"{"to":[2],"all":false,"sure":true,"outright":false,"not_for_marked":true,"new":null}"#;
        let (reply, _, _) = began_after("began-sure-other", Some(sure_other), Some(("m-b", "b"))).await;
        assert_eq!(sent_to(&reply), Some(vec!["c".to_string()]), "{}", reply.say);
        for (name, unsure) in [
            ("began-unsure-none", r#"{"to":[],"all":false,"sure":false,"outright":false,"not_for_marked":false,"new":null}"#),
            ("began-unsure-it", r#"{"to":[1],"all":false,"sure":false,"outright":false,"not_for_marked":false,"new":null}"#),
        ] {
            let (reply, reached, _) = began_after(name, Some(unsure), Some(("m-b", "b"))).await;
            assert_eq!((sent_to(&reply), reply.ask.is_empty()), (Some(vec!["b".to_string()]), true), "{name}: {}", reply.say);
            assert_eq!(reached.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["b"], "{name}");
        }
        // his words point away from it, and the model cannot say where: he is asked, and it is not offered first
        let away = r#"{"to":[],"all":false,"sure":false,"outright":false,"not_for_marked":true,"new":null}"#;
        let (reply, reached, _) = began_after("began-away", Some(away), Some(("m-b", "b"))).await;
        assert!(reached.is_empty() && reply.question.is_some() && sent_to(&reply).is_none(), "{}", reply.say);
        assert_eq!(reply.ask, ids(&["c", "b", "a"]));
        // read as for several he did not call on together: held and asked, the one he began after first
        let several = r#"{"to":[2,1],"all":false,"sure":true,"outright":false,"not_for_marked":false,"new":null}"#;
        let (reply, reached, _) = began_after("began-several", Some(several), Some(("m-b", "b"))).await;
        assert!(reached.is_empty() && reply.ask_all, "{}", reply.say);
        assert_eq!(reply.ask, ids(&["b", "c"]));
        // from a phone that does not say what he began after, an unsure answer asks him, as it always has
        let (reply, reached, _) = began_after("began-old-phone", Some(r#"{"to":[],"all":false,"sure":false,"outright":false,"new":null}"#), None).await;
        assert!(reached.is_empty() && reply.question.is_some(), "{}", reply.say);
        assert_eq!(reply.ask, ids(&["c", "b", "a"]));
    }

    /// With no model to read his words, nothing is sent on what he began after alone: he is asked, and that agent
    /// is offered first. A message or an agent this computer cannot place changes nothing.
    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn with_no_model_he_is_asked_and_offered_first_the_agent_he_began_after() {
        let ids = |of: &[&str]| of.iter().map(|&id| airband_core::ids::AgentId::from(id)).collect::<Vec<_>>();
        let (reply, reached, _) = began_after("began-no-model", None, Some(("m-b", "b"))).await;
        assert!(reached.is_empty() && reply.question.is_some(), "{}", reply.say);
        assert_eq!(reply.ask, ids(&["b", "c", "a"]));
        let (reply, _, _) = began_after("began-no-model-none", None, None).await;
        assert_eq!(reply.ask, ids(&["c", "b", "a"]));
        // an agent this computer does not have is no one to lean to
        let (reply, _, _) = began_after("began-no-model-gone", None, Some(("m-x", "x"))).await;
        assert_eq!(reply.ask, ids(&["c", "b", "a"]));
    }

    /// The model's question, and what he was answered, for words he typed in the chat of everyone with a routing
    /// model that answers `answer`: this computer has agents a, b and c (b wrote about pictures earlier), and
    /// `setup` adds whatever else the case needs.
    #[cfg(unix)]
    async fn asked_with(name: &str, answer: &str, setup: impl FnOnce(&mut Inner), said: airband_core::radio::Utterance) -> (Reply, Vec<(String, String)>, String) {
        let asked = std::env::temp_dir().join(format!("airband-{name}-{}.txt", crate::config::random_hex(6)));
        let reader = serde_json::json!({ "summarizer": { "kind": "command", "offer": "own", "argv": ["sh", "-c", format!("cat > '{}'; echo '{answer}'", asked.display())] } });
        let ways = Arc::new(crate::tower::edges::deliver::FakeWays::default());
        let app = crate::tower::http::tests::app_on(name, reader, Arc::new(crate::tower::edges::procs::SystemProcs), Some(ways.clone()));
        {
            let mut inner = app.change();
            for id in ["a", "b", "c"] {
                let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(airband_core::agent::Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with(id, "test") };
                inner.check_in(&a).unwrap();
            }
            let s = inner.find("b").unwrap().clone();
            inner.record(Entry::said("m-b".into(), &s, Some(Kind::Report), "Agent pictures now load from the asset store.".into()));
            setup(&mut inner);
        }
        let text = said.text.clone();
        let reply = on_utterance(&app, "radio", &text, &said).await;
        let reached = ways.0.lock().unwrap().clone();
        let question = std::fs::read_to_string(&asked).unwrap_or_default();
        let _ = std::fs::remove_file(&asked);
        (reply, reached, question)
    }

    /// What he typed on build 142, in the chat of everyone, with nobody picked, right after airband 1 (on his
    /// other computer, the Mac mini) wrote him two lines about builds 142 and 143: "how come 142 still doesn't have
    /// the avatar pic for agent to agent messages". The words went to his main computer, which has none of the
    /// Mac mini's agents; the Mac mini's were listed in the phone's order and cut at eight, so airband 1, the agent he
    /// began after, was never shown to the model, nobody was marked, and he was asked "Who is this for?".
    /// Now it is listed first among the other computer's agents, marked, with the lines he was reading under who
    /// said each: an unsure answer that points nowhere else goes to it on the Mac mini.
    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn words_about_what_an_agent_on_another_computer_just_said_go_to_it() {
        let text = "how come 142 still doesn't have the avatar pic for agent to agent messages";
        // the Mac mini's agents, airband 1 the ninth of them in his list
        let mut others: Vec<airband_core::radio::Other> = (1..=8)
            .map(|i| airband_core::radio::Other { id: format!("mini-{i}").as_str().into(), callsign: format!("catalog {i}"), group: "catalog".into(), team: airband_core::ids::TeamId::new("/mini/catalog"), badge: format!("C{i}"), said: format!("Catalog step {i} done."), ago: 3600 })
            .collect();
        others.push(airband_core::radio::Other { id: "a1".into(), callsign: "airband 1".into(), group: "airband".into(), team: airband_core::ids::TeamId::new("/mini/airband"), badge: "A1".into(), said: "143 adds the Settings fix; I'll upload it next.".into(), ago: 60 });
        let recent = vec![
            airband_core::radio::RecentLine { agent: Some("b".into()), his: false, to: Vec::new(), said: "Agent pictures now load from the asset store.".into(), ago: 900 },
            airband_core::radio::RecentLine { agent: Some("a1".into()), his: false, to: Vec::new(), said: "TestFlight 142 is up: the route fix and the picture swipe.".into(), ago: 120 },
            airband_core::radio::RecentLine { agent: Some("a1".into()), his: false, to: Vec::new(), said: "143 adds the Settings fix; I'll upload it next.".into(), ago: 60 },
        ];
        let said = airband_core::radio::Utterance { text: text.into(), id: "u1".into(), others, began_after: Some(airband_core::radio::BeganAfter { message: "on-the-mini".into(), agent: "a1".into() }), recent, ..Default::default() };
        let unsure = r#"{"to":[],"all":false,"sure":false,"outright":false,"not_for_marked":false,"new":null}"#;
        let (reply, reached, question) = asked_with("route-142", unsure, |_| {}, said).await;
        // it goes to airband 1, on the computer that has it: nothing here, and nothing asked
        assert_eq!(reply.elsewhere.as_ref().map(|a| a.as_str()), Some("a1"), "{}: {question}", reply.say);
        assert!(reached.is_empty() && reply.question.is_none() && reply.ask.is_empty());
        // the model was shown it, marked, ahead of the other computer's agents
        let marked: Vec<&str> = question.lines().filter(|l| l.contains("; wrote to the user last before the user began this message")).collect();
        let [line] = marked.as_slice() else { panic!("one agent marked: {question}") };
        let n = line.split('.').next().unwrap();
        assert!(line.starts_with(&format!("{n}. airband 1 (")), "{line}");
        assert!(question.lines().position(|l| l == *line) < question.lines().position(|l| l.starts_with("catalog 1") || l.contains(". catalog 1 (")), "{question}");
        // with the lines he was reading, oldest first, each under who said it: airband 1 by its number
        let latest: Vec<&str> = question.lines().filter(|l| l.starts_with("- ")).collect();
        assert_eq!(latest.len(), 3, "{question}");
        assert!(latest[1].starts_with(&format!("- {n}. airband 1 (")) && latest[1].ends_with("TestFlight 142 is up: the route fix and the picture swipe."), "{latest:?}");
        assert!(latest[2].starts_with(&format!("- {n}. airband 1 (")), "{latest:?}");
        assert!(question.contains("are for the agent that said it"), "the rule that reads them: {question}");
        // read as for another agent, plainly: it goes there, as before
        let other = r#"{"to":[2],"all":false,"sure":true,"outright":false,"not_for_marked":true,"new":null}"#;
        let said = airband_core::radio::Utterance { text: text.into(), id: "u2".into(), began_after: Some(airband_core::radio::BeganAfter { message: "on-the-mini".into(), agent: "a1".into() }), ..Default::default() };
        let (reply, reached, _) = asked_with("route-142-other", other, |_| {}, said).await;
        assert!(reply.elsewhere.is_none() && reached.len() == 1, "{}", reply.say);
        // and when it is truly unclear (pointing away, nowhere in particular), he is still asked
        let away = r#"{"to":[],"all":false,"sure":false,"outright":false,"not_for_marked":true,"new":null}"#;
        let said = airband_core::radio::Utterance { text: text.into(), id: "u3".into(), began_after: Some(airband_core::radio::BeganAfter { message: "on-the-mini".into(), agent: "a1".into() }), ..Default::default() };
        let (reply, reached, _) = asked_with("route-142-away", away, |_| {}, said).await;
        assert!(reached.is_empty() && reply.elsewhere.is_none() && reply.question.is_some(), "{}", reply.say);
    }

    /// The same words, when airband 1 is on the computer they went to, from a phone that sends no lines of its
    /// own (build 142): the model is shown this computer's last lines, airband 1's two among them under its
    /// number, so "142" can be read as answering the line that said it, not only its last.
    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn without_the_phones_lines_the_model_reads_this_computers_last_lines() {
        let text = "how come 142 still doesn't have the avatar pic for agent to agent messages";
        let unsure = r#"{"to":[],"all":false,"sure":false,"outright":false,"not_for_marked":false,"new":null}"#;
        let setup = |inner: &mut Inner| {
            let a = airband_core::agent::Agent { cwd: Some("/x/airband".into()), deliver: Some(airband_core::agent::Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with("a1", "test") };
            inner.check_in(&a).unwrap();
            let s = inner.find("a1").unwrap().clone();
            inner.record(Entry::said("m-142".into(), &s, Some(Kind::Report), "TestFlight 142 is up: the route fix and the picture swipe.".into()));
            inner.record(Entry::said("m-143".into(), &s, Some(Kind::Report), "143 adds the Settings fix; I'll upload it next.".into()));
        };
        let said = airband_core::radio::Utterance { text: text.into(), id: "u1".into(), began_after: Some(airband_core::radio::BeganAfter { message: "m-143".into(), agent: "a1".into() }), ..Default::default() };
        let (reply, reached, question) = asked_with("route-142-here", unsure, setup, said).await;
        assert_eq!(sent_to(&reply), Some(vec!["a1".to_string()]), "{}: {question}", reply.say);
        assert_eq!(reached.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["a1"]);
        let latest: Vec<&str> = question.lines().filter(|l| l.starts_with("- ")).collect();
        assert_eq!(latest.len(), 3, "b's, then airband 1's two: {question}");
        assert!(latest[0].ends_with("Agent pictures now load from the asset store.") && !latest[0].starts_with("- 1. "), "{latest:?}");
        assert!(latest[1].starts_with("- 1. ") && latest[1].ends_with("TestFlight 142 is up: the route fix and the picture swipe."), "{latest:?}");
        assert!(latest[2].starts_with("- 1. ") && latest[2].ends_with("143 adds the Settings fix; I'll upload it next."), "{latest:?}");
    }

    /// A routing model that answers `answer`, and writes the question it was asked into `asked`: a program every
    /// system the tower runs on can start.
    fn stand_in(asked: &std::path::Path, answer: &str) -> Vec<String> {
        #[cfg(unix)]
        {
            vec!["sh".into(), "-c".into(), format!("cat > '{}'; echo '{answer}'", asked.display())]
        }
        // A batch file of its own, as cmd reads quotes in a command line as nothing else does. It says it was
        // asked, not what: what the question holds is looked at where `sh` reads it whole.
        #[cfg(windows)]
        {
            let (answers, script) = (asked.with_extension("answer"), asked.with_extension("cmd"));
            std::fs::write(&answers, answer).unwrap();
            std::fs::write(&script, format!("@echo asked> \"{}\"\r\n@type \"{}\"\r\n", asked.display(), answers.display())).unwrap();
            vec![script.display().to_string()]
        }
    }

    /// What he was answered, what reached whom, and the routing model's question (empty when it was never asked),
    /// for what he said to a tower with these agents (id and folder) and whatever else `setup` puts there.
    async fn routed(name: &str, answer: &str, agents: &[(&str, &str)], setup: impl FnOnce(&mut Inner), said: airband_core::radio::Utterance) -> (Reply, Vec<(String, String)>, String) {
        let asked = std::env::temp_dir().join(format!("airband-{name}-{}.txt", crate::config::random_hex(6)));
        let reader = serde_json::json!({ "summarizer": { "kind": "command", "offer": "own", "argv": stand_in(&asked, answer) } });
        let ways = Arc::new(crate::tower::edges::deliver::FakeWays::default());
        let app = crate::tower::http::tests::app_on(name, reader, Arc::new(crate::tower::edges::procs::SystemProcs), Some(ways.clone()));
        {
            let mut inner = app.change();
            for (id, folder) in agents {
                let a = airband_core::agent::Agent { cwd: Some((*folder).into()), deliver: Some(airband_core::agent::Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with(*id, "test") };
                inner.check_in(&a).unwrap();
            }
            setup(&mut inner);
        }
        let text = said.text.clone();
        let reply = on_utterance(&app, "radio", &text, &said).await;
        let reached = ways.0.lock().unwrap().clone();
        let question = std::fs::read_to_string(&asked).unwrap_or_default();
        for made in [asked.clone(), asked.with_extension("answer"), asked.with_extension("cmd")] {
            let _ = std::fs::remove_file(made);
        }
        (reply, reached, question)
    }

    /// One agent's message to another on two of his computers, as the chat records it ([`crate::tower::peers`]):
    /// a quiet note about the agent here, `a`.
    fn between(id: &str, a: &str, own_answer: bool, words: &str) -> Entry {
        let peer = airband_core::radio::PeerLine { thread: "th1".into(), agent: Some(a.into()), own_answer, wrote: !own_answer, writer: None, reader: None };
        Entry { id: id.into(), from: "mac · airband 1 → pc-bb · pc bb airband 2".into(), kind: Some(Kind::Fyi), full: words.into(), peer: Some(peer), ..Entry::default() }
    }
    const ASKED: &str = "Can you run the Windows build of 0.9.31?";
    const ANSWERED: &str = "Build passed on Windows. Want me to publish it?";
    const QUESTION: &str = "Ship 0.9.31 to TestFlight now?";
    /// A routing model that would send his words to the second agent listed, sure of it.
    const SECOND: &str = r#"{"to":[2],"all":false,"sure":true,"outright":false,"not_for_marked":true,"new":null}"#;

    /// What happened to him on 0.9.30: airband 1, on the Mac, asked pc bb airband 2 (on the PC) about the Windows
    /// build and was answered, then asked him "Ship 0.9.31 to TestFlight now?" on a card. His "No" from the
    /// card's own microphone or its own keyboard carries the card (`re`, the message he picked by answering it),
    /// so it goes to airband 1 on the computer that has the card, and no model is asked who it is for.
    #[tokio::test(flavor = "current_thread")]
    async fn an_answer_from_a_question_card_goes_to_its_asker_and_no_model_is_asked() {
        let setup = |inner: &mut Inner| {
            inner.record(between("p1", "a1", false, ASKED));
            inner.record(between("p2", "a1", false, ANSWERED));
            let s = inner.find("a1").unwrap().clone();
            inner.record(Entry { options: vec!["Yes".into(), "No".into()], ..Entry::said("q1".into(), &s, Some(Kind::NeedsYou), QUESTION.into()) });
        };
        // from the card's microphone, then from its keyboard
        for spoken in [true, false] {
            let said = airband_core::radio::Utterance { text: "No".into(), id: "u1".into(), re: Some("q1".into()), spoken, ..Default::default() };
            let (reply, reached, question) = routed("route-card", SECOND, &[("a1", "/x/airband"), ("b", "/x/shop"), ("c", "/x/shop")], setup, said).await;
            assert_eq!(reached.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["a1"], "{}", reply.say);
            assert!(reached[0].1.ends_with("No"), "{reached:?}");
            assert!(question.is_empty(), "no model is asked: {question}");
        }
    }

    /// The same, on the computer his words go to with nobody picked (the PC, which has pc bb airband 2 and not
    /// airband 1): typed in the box at the bottom, with the card still open. The routing model decides, as for
    /// anything he types there, and what the two agents said to each other is nowhere in what it is shown: not
    /// the message, not pc bb airband 2's answer (its own line, which its tool called a question), so neither
    /// can be taken for something he is answering. Unsure, it leans to airband 1, the one he began after.
    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn typed_in_the_box_with_a_card_open_the_router_decides_and_never_sees_what_agents_said_to_each_other() {
        let setup = |inner: &mut Inner| {
            inner.record(between("p1", "a2", false, ASKED));
            let s = inner.find("a2").unwrap().clone();
            inner.record(Entry { peer_turn: Some(PeerTurn::Between), ..Entry::said("p-said".into(), &s, Some(Kind::NeedsYou), ANSWERED.into()) });
            inner.record(between("p2", "a2", true, ANSWERED));
        };
        let airband_1 = airband_core::radio::Other { id: "a1".into(), callsign: "airband 1".into(), group: "airband".into(), team: airband_core::ids::TeamId::new("/mini/airband"), badge: "A1".into(), said: QUESTION.into(), ago: 30 };
        let line = airband_core::radio::RecentLine { agent: Some("a1".into()), his: false, to: Vec::new(), said: QUESTION.into(), ago: 30 };
        // pc bb airband 2, here as "windows one", told apart from airband 1 by its letters as on his phone
        let agents = [("a2", "/x/windows"), ("b", "/x/shop"), ("c", "/x/shop")];
        let unsure = r#"{"to":[],"all":false,"sure":false,"outright":false,"not_for_marked":false,"new":null}"#;
        let said = airband_core::radio::Utterance { text: "No".into(), id: "u1".into(), others: vec![airband_1.clone()], began_after: Some(airband_core::radio::BeganAfter { message: "q1".into(), agent: "a1".into() }), recent: vec![line], ..Default::default() };
        let (reply, reached, question) = routed("route-box", unsure, &agents, setup, said).await;
        assert!(!question.is_empty(), "the router decides");
        assert_eq!(reply.elsewhere.as_ref().map(|a| a.as_str()), Some("a1"), "{}: {question}", reply.say);
        assert!(reached.is_empty());
        assert!(question.contains(QUESTION) && !question.contains(ASKED) && !question.contains(ANSWERED), "{question}");
        // a radio that sends no lines of its own: this computer's last lines have none of theirs either
        let said = airband_core::radio::Utterance { text: "No".into(), id: "u2".into(), others: vec![airband_1.clone()], ..Default::default() };
        let (_, _, question) = routed("route-box-own", unsure, &agents, setup, said).await;
        assert!(!question.is_empty() && !question.contains(ASKED) && !question.contains(ANSWERED), "{question}");
        // nor is pc bb airband 2's answer what he began after, though a radio took it for a line to him
        let said = airband_core::radio::Utterance { text: "No".into(), id: "u3".into(), others: vec![airband_1], began_after: Some(airband_core::radio::BeganAfter { message: "p-said".into(), agent: "a2".into() }), ..Default::default() };
        let (_, _, question) = routed("route-box-began", unsure, &agents, setup, said).await;
        assert!(!question.contains(ANSWERED) && !question.contains("wrote to the user last"), "{question}");
    }

    /// An agent he picked in the box is whom his words go to, card open or not: nothing is read.
    #[tokio::test(flavor = "current_thread")]
    async fn a_pick_in_the_box_wins_with_a_card_open() {
        let setup = |inner: &mut Inner| {
            let s = inner.find("a1").unwrap().clone();
            inner.record(between("p1", "a1", false, ASKED));
            inner.record(Entry { options: vec!["Yes".into(), "No".into()], ..Entry::said("q1".into(), &s, Some(Kind::NeedsYou), QUESTION.into()) });
        };
        let said = airband_core::radio::Utterance { text: "No".into(), id: "u1".into(), to: vec!["b".into()], ..Default::default() };
        let (reply, reached, question) = routed("route-pick", SECOND, &[("a1", "/x/airband"), ("b", "/x/shop"), ("c", "/x/shop")], setup, said).await;
        assert_eq!(reached.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["b"], "{}", reply.say);
        assert!(question.is_empty(), "{question}");
    }

    #[test]
    fn a_button_that_hands_the_question_back_is_worded_by_the_tower_and_no_other_is() {
        assert_eq!(button_words(Some(&Act::YourCall)), Some(airband_core::routing::YOUR_CALL));
        assert_eq!(button_words(Some(&Act::Option { index: 0 })), None);
        assert_eq!(button_words(None), None);
    }

    fn answering(text: &str, question: &str) -> airband_core::radio::Utterance {
        airband_core::radio::Utterance { text: text.into(), answers: Some(airband_core::ids::QuestionId::new(question)), ..Default::default() }
    }

    #[tokio::test]
    async fn an_idea_waiting_for_its_project_is_kept_when_no_model_can_read_his_answer() {
        // no model is set here, so asking one fails
        let app = crate::tower::http::tests::app("idea-kept");
        let idea = Idea { task: "add a cart".into(), ..Idea::default() };
        app.change().call("radio").hold_unplaced(Unplaced { question: QuestionId::new("q1"), idea: idea.clone() });
        let places = [Place { name: "shop".into(), folder: "/w/shop".into() }, Place { name: "garden".into(), folder: "/w/garden".into() }];
        let reply = new_agent(&app, "radio", "the shop", &answering("the shop", "q1"), "", &Default::default(), &places).await;
        let reply = reply.expect("he is told");
        assert_eq!(reply.question.as_ref().map(airband_core::ids::QuestionId::as_str), Some("q1"), "{}", reply.say);
        assert_eq!(app.change().call("radio").unplaced_for(Some("q1")), Some(Unplaced { question: QuestionId::new("q1"), idea }));
    }

    /// Agents a and b in the shop team, c and d in garden, with ways in. b wrote him, then c (garden) did, and he
    /// began his words after c's. He says them in the shop's room (the utterance's scope), and a routing model
    /// answers `answer` (none: no model at all). What he was answered, what reached whom, and the question put.
    #[cfg(unix)]
    async fn in_the_shops_room(name: &str, answer: Option<&str>) -> (Reply, Vec<(String, String)>, String) {
        let asked = std::env::temp_dir().join(format!("airband-{name}-{}.txt", crate::config::random_hex(6)));
        let reader = match answer {
            Some(answer) => serde_json::json!({ "summarizer": { "kind": "command", "offer": "own", "argv": ["sh", "-c", format!("cat > '{}'; echo '{answer}'", asked.display())] } }),
            None => serde_json::json!({}),
        };
        let ways = Arc::new(crate::tower::edges::deliver::FakeWays::default());
        let app = crate::tower::http::tests::app_on(name, reader, Arc::new(crate::tower::edges::procs::SystemProcs), Some(ways.clone()));
        let shop = {
            let mut inner = app.change();
            for (id, folder) in [("a", "/x/shop"), ("b", "/x/shop"), ("c", "/x/garden"), ("d", "/x/garden")] {
                let a = airband_core::agent::Agent { cwd: Some(folder.into()), deliver: Some(airband_core::agent::Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with(id, "test") };
                inner.check_in(&a).unwrap();
            }
            recent_reports(&mut inner);
            inner.find("a").unwrap().team.clone()
        };
        assert_ne!(Some(&shop), app.read().find("c").map(|s| &s.team), "two teams");
        let began_after = Some(airband_core::radio::BeganAfter { message: "m-c".into(), agent: "c".into() });
        let said = airband_core::radio::Utterance { text: "yes go ahead".into(), id: "u1".into(), scope: Some(shop), began_after, ..Default::default() };
        let reply = on_utterance(&app, "radio", "yes go ahead", &said).await;
        let reached = ways.0.lock().unwrap().clone();
        let question = std::fs::read_to_string(&asked).unwrap_or_default();
        let _ = std::fs::remove_file(&asked);
        (reply, reached, question)
    }

    /// In a team's room, everything his words are read against is that team's: the model is shown its agents
    /// alone, and nobody outside it is marked as the one he began after, even when another team's agent wrote
    /// him last.
    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn in_a_teams_room_the_model_is_shown_that_teams_agents_alone() {
        let answer = r#"{"to":[1],"all":false,"sure":true,"outright":false,"not_for_marked":false,"new":null}"#;
        let (reply, _, question) = in_the_shops_room("scope-prompt", Some(answer)).await;
        let listed: Vec<&str> = question.lines().filter(|l| l.chars().next().is_some_and(|c| c.is_ascii_digit())).collect();
        assert_eq!(listed.len(), 2, "{question}");
        assert!(listed.iter().all(|l| l.contains("shop") && !l.contains("garden") && !l.contains("Biking")), "{listed:?}");
        assert!(listed[0].ends_with(": The refund page is ready. Ship it?"), "{listed:?}");
        assert!(!question.contains("wrote to the user last before the user began this message"), "an agent of another team was marked");
        assert_eq!(sent_to(&reply), Some(vec!["b".to_string()]), "{}", reply.say);
    }

    /// In a team's room, every choice he is offered and every choice made for him is of that team: with no model,
    /// when the model is unsure (and the agent he began after is another team's), when it reads his words as for
    /// all of them, and when it names a number past the list.
    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn in_a_teams_room_he_is_offered_and_sent_to_that_teams_agents_alone() {
        let ids = |of: &[&str]| of.iter().map(|&id| airband_core::ids::AgentId::from(id)).collect::<Vec<_>>();
        // no model: he is asked, among the shop's agents
        let (reply, reached, _) = in_the_shops_room("scope-no-model", None).await;
        assert!(reached.is_empty() && reply.question.is_some(), "{}", reply.say);
        assert_eq!(reply.ask, ids(&["b", "a"]));
        // unsure, pointing nowhere: nothing leans to the garden agent he began after; he is asked among the shop's
        let unsure = r#"{"to":[],"all":false,"sure":false,"outright":false,"not_for_marked":false,"new":null}"#;
        let (reply, reached, _) = in_the_shops_room("scope-unsure", Some(unsure)).await;
        assert!(reached.is_empty() && reply.question.is_some(), "{}", reply.say);
        assert_eq!(reply.ask, ids(&["b", "a"]));
        // everyone: everyone in the room, held to check
        let all = r#"{"to":[],"all":true,"sure":true,"outright":false,"not_for_marked":false,"new":null}"#;
        let (reply, reached, _) = in_the_shops_room("scope-all", Some(all)).await;
        assert!(reached.is_empty() && reply.ask_all, "{}", reply.say);
        assert_eq!(reply.ask, ids(&["b", "a"]));
        // said outright: they go, to the room's agents alone
        let outright = r#"{"to":[],"all":true,"sure":true,"outright":true,"not_for_marked":false,"new":null}"#;
        let (reply, reached, _) = in_the_shops_room("scope-outright", Some(outright)).await;
        assert_eq!(sent_to(&reply), Some(vec!["a".to_string(), "b".to_string()]), "{}", reply.say);
        assert_eq!(reached.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        // a number past the list is nobody: he is asked among the shop's
        let past = r#"{"to":[3],"all":false,"sure":true,"outright":false,"not_for_marked":false,"new":null}"#;
        let (reply, reached, _) = in_the_shops_room("scope-past", Some(past)).await;
        assert!(reached.is_empty(), "{reached:?}");
        assert_eq!(reply.ask, ids(&["b", "a"]));
    }

    #[tokio::test]
    async fn an_idea_waiting_for_its_project_is_not_taken_by_words_that_pick_an_agent() {
        let app = crate::tower::http::tests::app("idea-picked");
        app.change().call("radio").hold_unplaced(Unplaced { question: QuestionId::new("q1"), idea: Idea { task: "add a cart".into(), ..Idea::default() } });
        let said = airband_core::radio::Utterance { to: vec!["a".into()], ..answering("hello", "q1") };
        assert!(new_agent(&app, "radio", "hello", &said, "", &Default::default(), &[]).await.is_none());
        assert!(app.change().call("radio").unplaced_for(Some("q1")).is_some());
    }

    #[tokio::test]
    async fn his_first_words_are_kept_when_no_model_can_read_who_he_says_they_are_for() {
        let app = crate::tower::http::tests::app("asked-kept");
        app.change().call("radio").ask(asked("q1"));
        let Err(reply) = addressed(&app, "radio", "the first one", &answering("the first one", "q1"), None, String::new(), &Default::default(), &[]).await else { panic!("it is not sent anywhere") };
        assert_eq!(reply.question.as_ref().map(airband_core::ids::QuestionId::as_str), Some("q1"), "{}", reply.say);
        assert_eq!(app.change().call("radio").asked_for(Some("q1")), Some(asked("q1")));
    }

    #[tokio::test]
    async fn only_an_answer_that_sends_his_first_words_says_it_settled_the_question() {
        let app = crate::tower::http::tests::app("asked-settles");
        {
            let mut inner = app.change();
            let a = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
            let _ = inner.check_in(&a);
        }
        // he picked the agent and said nothing more: his first words go, and the question is settled by them
        app.change().call("radio").ask(asked("q1"));
        let Ok(to) = addressed(&app, "radio", "", &airband_core::radio::Utterance { to: vec!["a".into()], ..answering("", "q1") }, None, String::new(), &Default::default(), &[]).await else { panic!("it goes to the agent picked") };
        assert_eq!((to.rest.as_str(), to.settles.as_ref().map(QuestionId::as_str)), ("ship it", Some("q1")));
        // he picked the agent and said new words: those go, and his first words are not what went
        app.change().call("radio").ask(asked("q2"));
        let Ok(to) = addressed(&app, "radio", "leave it", &airband_core::radio::Utterance { to: vec!["a".into()], ..answering("leave it", "q2") }, None, String::new(), &Default::default(), &[]).await else { panic!("it goes to the agent picked") };
        assert_eq!((to.rest.as_str(), to.settles), ("leave it", None));
    }

    fn asked(question: &str) -> Asked {
        Asked { question: QuestionId::new(question), words: "ship it".into(), files: "\n[file]".into(), group: Vec::new(), offered: Vec::new() }
    }

    #[test]
    fn a_question_is_let_go_only_by_its_own_id_and_a_newer_one_is_never_taken_for_it() {
        let mut call = super::super::Call::default();
        call.ask(asked("q2"));
        // an answer to an older question reads nothing, and settling that older question lets nothing go
        assert_eq!(call.asked_for(Some("q1")), None);
        call.resolve_asked(&QuestionId::new("q1"), airband_core::radio::Stale::Sent);
        assert_eq!(call.asked_for(Some("q2")), Some(asked("q2")));
        // its own answer reads it without taking it; only settling it lets it go
        assert_eq!(call.asked_for(Some("q2")), Some(asked("q2")));
        assert!(call.asked_for(Some("q2")).is_some());
        call.resolve_asked(&QuestionId::new("q2"), airband_core::radio::Stale::Sent);
        assert_eq!(call.asked_for(Some("q2")), None);
        let idea = Idea { task: "add a cart".into(), ..Idea::default() };
        call.hold_unplaced(Unplaced { question: QuestionId::new("q3"), idea });
        call.resolve_unplaced(&QuestionId::new("q1"));
        assert!(call.unplaced_for(Some("q3")).is_some() && call.unplaced_for(None).is_none());
        call.resolve_unplaced(&QuestionId::new("q3"));
        assert_eq!(call.unplaced_for(Some("q3")), None);
    }

    #[tokio::test]
    async fn an_answer_that_names_no_one_settles_the_question_and_lets_his_first_words_go() {
        // a tag alone answers it: his first words go to the agent tagged, and nothing is left held
        let app = crate::tower::http::tests::app("asked-settled");
        app.change().call("radio").ask(asked("q1"));
        let _ = addressed(&app, "radio", "", &airband_core::radio::Utterance { to: vec!["gone".into()], ..answering("", "q1") }, None, String::new(), &Default::default(), &[]).await;
        // the agent picked is not running, so he is told; the question is still his to answer
        assert_eq!(app.change().call("radio").asked_for(Some("q1")), Some(asked("q1")));
        // a control that comes with the answer settles it
        let _ = addressed(&app, "radio", "", &answering("", "q1"), Some(Control::Skip), String::new(), &Default::default(), &[]).await;
        assert_eq!(app.change().call("radio").asked_for(Some("q1")), None);
    }

    #[tokio::test]
    async fn spoken_leading_address_routes_without_a_model_and_never_loses_new_message_on_stale_question() {
        let app = crate::tower::http::tests::app("spoken-no-loss");
        let add = |id: &str, cwd: &str, team: &str, name: &str| {
            let mut inner = app.change();
            let a = airband_core::agent::Agent { cwd: Some(cwd.into()), ..crate::adapters::agent_with(id, "test") };
            let _ = inner.check_in(&a);
            inner.rename(id, airband_core::routing::Callsign { project: team.into(), number: name.into(), named: true, with_team: false });
        };
        add("m1", "/x/shop", "shop", "video maker");
        add("g1", "/x/garden", "garden", "greeting");
        add("p1", "/x/garden", "garden", "planter");
        add("q1", "/x/catalog", "catalog", "interactive quick start guide");

        // Stale "Who is that for?" still open on the tower, and phone accidentally sends its id on a brand-new message.
        app.change().call("radio").ask(Asked {
            question: QuestionId::new("q-stale"),
            words: "old message".into(),
            files: String::new(),
            group: Vec::new(),
            offered: vec!["m1".into(), "g1".into(), "p1".into()],
        });
        let fresh = "Okay, to the to interactive quick start guide. Even worse, my message disappeared.";
        let got = addressed(&app, "radio", fresh, &answering(fresh, "q-stale"), None, String::new(), &Default::default(), &[]).await;
        let to = got.expect("brand-new spoken message must route cleanly and never be swallowed by stale question");
        assert_eq!(to.targets.iter().map(|s| s.agent.id.as_str()).collect::<Vec<_>>(), vec!["q1"]);
        assert_eq!(to.rest, fresh, "new message text must be preserved intact");
        assert_eq!(to.settles, None);
    }

    #[tokio::test]
    async fn fallback_who_for_ranks_matching_agents_first_and_quotes_the_message() {
        let app = crate::tower::http::tests::app("who-for-ranked");
        let add = |id: &str, cwd: &str, team: &str, name: &str| {
            let mut inner = app.change();
            let a = airband_core::agent::Agent { cwd: Some(cwd.into()), ..crate::adapters::agent_with(id, "test") };
            let _ = inner.check_in(&a);
            inner.rename(id, airband_core::routing::Callsign { project: team.into(), number: name.into(), named: true, with_team: false });
        };
        add("m1", "/x/shop", "shop", "video maker");
        add("g1", "/x/garden", "garden", "greeting");
        add("p1", "/x/garden", "garden", "planter");
        add("a1", "/x/catalog", "catalog", "interactive quick start guide");
        add("a2", "/x/catalog", "catalog", "voice model size");

        let words = "To Catalog. Speaker is not narrating anything.";
        let reply = addressed(&app, "radio", words, &airband_core::radio::Utterance { text: words.into(), ..Default::default() }, None, String::new(), &Default::default(), &[]).await.err().expect("two catalog agents ask who for");
        let ask_ids: Vec<&str> = reply.ask.iter().map(|id| id.as_str()).collect();
        assert!(ask_ids.iter().take(2).all(|id| *id == "a1" || *id == "a2"), "matching catalog agents must come first, got {ask_ids:?}");
        assert!(reply.say.contains("To Catalog. Speaker is not narrating"), "prompt must quote opening words: {}", reply.say);
        assert!(reply.say.contains("or someone else"), "prompt must mention other agents: {}", reply.say);
        assert!(reply.listen);

        // Answering with an ordinal or spoken name resolves deterministically without a model.
        let qid = reply.question.unwrap();
        let picked = addressed(&app, "radio", "the second one", &answering("the second one", qid.as_str()), None, String::new(), &Default::default(), &[]).await.expect("ordinal resolves without model");
        assert_eq!(picked.targets.len(), 1);
        assert_eq!(picked.targets[0].agent.id.as_str(), ask_ids[1]);
        assert_eq!(picked.rest, words);
    }

    #[test]
    fn spoken_consent_fast_paths_plain_verdicts_and_leaves_conditions_to_model() {
        assert_eq!(spoken_consent("Yes."), Some((true, false)));
        assert_eq!(spoken_consent("Go ahead!"), Some((true, false)));
        assert_eq!(spoken_consent("always allow"), Some((true, true)));
        assert_eq!(spoken_consent("No"), Some((false, false)));
        assert_eq!(spoken_consent("deny"), Some((false, false)));
        assert_eq!(spoken_consent("yes, but skip the migration"), None);
        assert_eq!(spoken_consent("whatever you think"), None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn replying_to_a_peer_or_workers_message_includes_it_as_context_for_the_recipient() {
        let ways = Arc::new(crate::tower::edges::deliver::FakeWays::default());
        let app = crate::tower::http::tests::app_on("peer-context", serde_json::json!({}), Arc::new(crate::tower::edges::procs::FakeProcs::ending_after(Some(0))), Some(ways.clone()));
        {
            let mut inner = app.change();
            for id in ["wq", "lead", "worker"] {
                let a = airband_core::agent::Agent { cwd: Some("/x/arcady".into()), deliver: Some(airband_core::agent::Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with(id, "test") };
                inner.check_in(&a).unwrap();
            }
            inner.log.push(Entry {
                id: "peer-1".into(),
                from: "pc-bb · arcady midsummer → pc-bb · arcady world quality".into(),
                agent: None,
                short: Some("Scene 88 stills are done.".into()),
                full: "Scene 88 stills are done.".into(),
                peer: Some(airband_core::radio::PeerLine { thread: "th-1".into(), agent: Some("wq".into()), own_answer: false, wrote: false, writer: None, reader: None }),
                ..Entry::default()
            });
            inner.log.push(Entry {
                id: "worker-1".into(),
                from: "arcady midsummer".into(),
                agent: Some("worker".into()),
                short: Some("Build failed on shader.".into()),
                full: "Build failed on shader.".into(),
                ..Entry::default()
            });
        }

        let peer_reply = airband_core::radio::Utterance {
            id: "u-peer".into(),
            text: "Did they remove lighting?".into(),
            to: vec!["wq".into()],
            re: Some("peer-1".into()),
            ..Default::default()
        };
        on_utterance(&app, "radio", &peer_reply.text, &peer_reply).await;
        let delivered = ways.0.lock().unwrap().clone();
        assert_eq!(delivered.len(), 1);
        assert!(delivered[0].1.contains("Regarding the message (pc-bb · arcady midsummer → pc-bb · arcady world quality, as the user was shown it): \"Scene 88 stills are done.\""), "{}", delivered[0].1);
        assert!(delivered[0].1.contains("Did they remove lighting?"), "{}", delivered[0].1);

        let lead_reply = airband_core::radio::Utterance {
            id: "u-lead".into(),
            text: "Have them retry.".into(),
            to: vec!["lead".into()],
            re: Some("worker-1".into()),
            ..Default::default()
        };
        on_utterance(&app, "radio", &lead_reply.text, &lead_reply).await;
        let delivered = ways.0.lock().unwrap().clone();
        assert_eq!(delivered.len(), 2);
        assert!(delivered[1].1.contains("Regarding the message from arcady midsummer (as the user was shown it): \"Build failed on shader.\""), "{}", delivered[1].1);
        assert!(delivered[1].1.contains("Have them retry."), "{}", delivered[1].1);
    }
}
