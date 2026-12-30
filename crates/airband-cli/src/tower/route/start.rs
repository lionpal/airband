//! Starting a new agent he asked for: where an idea goes when he named no place, and his answer to which.
use super::*;
use judge::{Followup, Picked};

/// What he is told to reply with when he names one of a list, and what it means.
const PICK_ONE: &str = "{\"number\":<the number it is listed under, or null>}";
const NONE_PICKED: &str = "Null if the user names none of them, rules one out without choosing another, or has gone on to say something else.";

/// He was asked which place an idea belongs in, and has said something. The place his words name, or nothing
/// when they are not an answer to that. `Err` when no model could say: then nothing is known either way.
pub(super) async fn named_project(app: &Arc<App>, idea: &str, said: &str, projects: &[Place]) -> Result<Option<Place>, String> {
    let prompt = Followup {
        before: format!("The user wanted a new coding agent started on this: \"{idea}\"\nThe user was asked which of the user's projects it is for:"),
        choices: projects.iter().map(|p| p.name.clone()).collect(),
        said,
        which: "with which project",
        names: "one (speech may write a name apart or misspell it)",
        new_message: "asks for other work or says something of its own",
        even: ", even when it mentions a project",
        form: PICK_ONE,
        fields: NONE_PICKED,
    }
    .question();
    let picked: Picked = judge::ask_for(&app.settings, prompt).await?;
    Ok(judge::listed(picked.number, projects).cloned())
}

/// The chat message that led into `start`, when it came from typing or speaking in chat (not the New Chat form).
/// Used to record his words and airband's follow-up question or refusal in the chat log so nothing disappears.
pub(super) struct FromChat<'a> {
    pub(super) id: &'a str,
    pub(super) scope: Option<&'a str>,
    pub(super) pictures: Vec<airband_core::radio::Picture>,
    pub(super) files: Vec<airband_core::radio::SentFile>,
}

/// Airband's own reply line recorded right after his message (a follow-up question or a refusal).
struct TowerReply {
    id: String,
    kind: Kind,
    text: String,
    options: Vec<String>,
}

/// Record his chat message and airband's reply (a follow-up question or refusal) in the log so his typed words
/// never vanish from the screen, even with voice off.
fn record_turn(app: &App, text: &str, chat: FromChat<'_>, place: Option<&Place>, reply: TowerReply) {
    let mut inner = app.change();
    let team = chat.scope.map(TeamId::new).or_else(|| place.and_then(|p| inner.folder_team(&p.folder)));
    let his_id = inner.his_line_id(chat.id);
    inner.record(Entry {
        id: his_id,
        from: HIM.into(),
        his: true,
        team: team.clone(),
        short: Some(text.to_string()),
        full: text.to_string(),
        pictures: chat.pictures,
        files: chat.files,
        ..Entry::default()
    });
    inner.record(Entry {
        id: reply.id,
        from: "airband".into(),
        team,
        kind: Some(reply.kind),
        short: Some(reply.text.clone()),
        full: reply.text,
        options: reply.options,
        aloud: Aloud::No,
        ..Entry::default()
    });
    inner.tell();
}

/// Record his follow-up reply to a launch question (e.g. tapping a launcher or project choice) when it settled
/// directly by launching an agent.
pub(super) fn record_chat_answer(app: &App, text: &str, chat: FromChat<'_>, place: Option<&Place>) {
    let mut inner = app.change();
    if !chat.id.is_empty() && inner.log.iter().any(|e| e.id == chat.id) {
        return;
    }
    let team = chat.scope.map(TeamId::new).or_else(|| place.and_then(|p| inner.folder_team(&p.folder)));
    let his_id = inner.his_line_id(chat.id);
    inner.record(Entry {
        id: his_id,
        from: HIM.into(),
        his: true,
        team,
        short: Some(text.to_string()),
        full: text.to_string(),
        pictures: chat.pictures,
        files: chat.files,
        ..Entry::default()
    });
    inner.tell();
}

/// Start the new agent he asked for. Where it goes was read with his words (`understand`): a repo he asked to
/// have cloned, or a new project he named, each made in the projects folder (`new_project`); a place he named
/// or the model chose; or, with one place, that one. With several, he is asked which; with none at all, what
/// to call a new project. Either way the idea is kept for his answer.
pub(super) async fn start(app: &Arc<App>, radio: &str, text: &str, idea: Idea, projects: &[Place], chat: Option<FromChat<'_>>) -> Reply {
    let say_err = |chat: Option<FromChat<'_>>, place: Option<&Place>, r: Reply| -> Reply {
        if let Some(chat) = chat {
            record_turn(app, text, chat, place, TowerReply { id: config::random_hex(8), kind: Kind::Report, text: r.say.clone(), options: Vec::new() });
            Reply { came: airband_core::radio::Came::Done, ..r }
        } else {
            r
        }
    };
    let ask_question = |chat: Option<FromChat<'_>>, place: Option<&Place>, question: &airband_core::ids::QuestionId, options: Vec<String>, r: Reply| -> Reply {
        if let Some(chat) = chat {
            record_turn(app, text, chat, place, TowerReply { id: question.as_str().to_string(), kind: Kind::NeedsYou, text: r.say.clone(), options });
            Reply { came: airband_core::radio::Came::Done, ..r }
        } else {
            r
        }
    };
    // nothing is cloned or made for an agent this computer cannot start
    if (idea.repo.is_some() || idea.name.is_some())
        && let Err(launch::Unsettled::Say(why, said)) = launch::starter(app, &idea, None)
    {
        return say_err(chat, None, launch::not_launched(why, said));
    }
    let place = match (&idea.repo, &idea.name, &idea.project, projects) {
        (Some(repo), ..) => match new_project::cloned(app, repo).await {
            Ok(place) => place,
            Err(why) => return say_err(chat, None, reply(why, false)),
        },
        (None, Some(name), None, _) => match new_project::made(app, name).await {
            Ok(place) => place,
            Err(why) => return say_err(chat, None, reply(why, false)),
        },
        (_, _, Some(place), _) => place.clone(),
        (None, None, None, _) if idea.task.is_empty() => {
            let question = new_question();
            let say = launch::what_to_do(None);
            app.change().call(radio).hold_untasked(Unplaced { question: question.clone(), idea });
            log(format!("← radio: {} characters → a new agent, no task yet", text.chars().count()));
            return ask_question(chat, None, &question, Vec::new(), Reply { say, listen: true, question: Some(question.clone()), ..Reply::default() });
        }
        (None, None, None, []) => {
            let question = new_question();
            app.change().call(radio).hold_unnamed(Unplaced { question: question.clone(), idea });
            log(format!("← radio: {} characters → a new agent, no project yet", text.chars().count()));
            return ask_question(chat, None, &question, Vec::new(), Reply { say: NAME_IT.into(), listen: true, question: Some(question.clone()), ..Reply::default() });
        }
        (None, None, None, [only]) => only.clone(),
        (None, None, None, _) => {
            let question = new_question();
            let say = which_project(projects);
            let options = if projects.len() <= 4 { projects.iter().map(|p| p.name.clone()).collect() } else { Vec::new() };
            app.change().call(radio).hold_unplaced(Unplaced { question: question.clone(), idea });
            log(format!("← radio: {} characters → a new agent, project not clear", text.chars().count()));
            return ask_question(chat, None, &question, options, Reply { say, listen: true, question: Some(question.clone()), ..Reply::default() });
        }
    };
    // several could start it and none is his usual: he is asked which, and the idea waits for his answer
    if let Err(launch::Unsettled::Which { what, among }) = launch::starter(app, &idea, None) {
        let question = new_question();
        let say = launch::Unsettled::Which { what, among: among.clone() }.words();
        let options = among.iter().map(|(_, n)| n.clone()).collect();
        // made or cloned already: what waits is an idea for that place
        let idea = Idea { project: Some(place.clone()), repo: None, name: None, ..idea };
        app.change().call(radio).hold_unstarted(Unstarted { question: question.clone(), asked: say.clone(), place: place.clone(), idea, among });
        log(format!("← radio: {} characters → a new agent, which launcher not clear", text.chars().count()));
        return ask_question(chat, Some(&place), &question, options, Reply { say, listen: true, question: Some(question.clone()), ..Reply::default() });
    }
    log(format!("← radio: {} characters → launch", text.chars().count()));
    let line_id = chat.as_ref().map(|c| app.read().his_line_id(c.id));
    match launch::launch_with_line(app, &place, &idea, None, launch::LaunchSource::User, line_id).await {
        Ok(r) => {
            if let Some(chat) = chat
                && idea.task.is_empty()
            {
                record_turn(app, text, chat, Some(&place), TowerReply { id: config::random_hex(8), kind: Kind::Report, text: r.say.clone(), options: Vec::new() });
                return Reply { came: airband_core::radio::Came::Done, ..r };
            }
            r
        }
        Err(refused) => {
            if matches!(refused.effect.as_deref(), Some(Effect::NotLaunched { why: airband_core::radio::NotLaunched::NeedsTask })) {
                let question = new_question();
                let idea = Idea { project: Some(place.clone()), repo: None, name: None, ..idea };
                app.change().call(radio).hold_untasked(Unplaced { question: question.clone(), idea });
                return ask_question(chat, Some(&place), &question, Vec::new(), Reply { question: Some(question.clone()), ..refused });
            }
            say_err(chat, Some(&place), refused)
        }
    }
}

/// What he is asked when there is nowhere to start a new agent yet.
const NAME_IT: &str = "What should I call the new project?";

/// The name a model reads in his answer to [`NAME_IT`], or null.
#[derive(serde::Deserialize)]
struct Named {
    name: Option<String>,
}
impl judge::Shaped for Named {
    fn shape() -> serde_json::Value {
        judge::object(&[("name", judge::words_or_null())])
    }
}

/// He was asked what to call a new project for an idea, and has said something. The name his words give it,
/// written as a folder's name, or nothing when they are not an answer to that. `Err` when no model could say.
pub(super) async fn named_new_project(app: &Arc<App>, idea: &str, said: &str) -> Result<Option<String>, String> {
    let prompt = format!(
        "The user wanted a new coding agent started on this: \"{idea}\"\nThere was no project for it yet, so the user was asked: \"{NAME_IT}\"\n\n\
         The user now says: \"{said}\"\n\n\
         Does that answer the question, and if so with what name? An answer does little more than give a name. Anything that asks for \
         other work or says something of its own is a new message and not an answer.\n\
         {} {{\"name\":<the name, written as a folder's name: lowercase, its words joined with -, or null>}}\n\
         Null if the user gives no name.",
        judge::REPLY_WITH
    );
    let named: Named = judge::ask_for(&app.settings, prompt).await?;
    Ok(named.name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()))
}

/// He was asked which of several ways of starting an agent should start one, and has said something. The one
/// his words name, or nothing when they are not an answer to that. `Err` when no model could say.
pub(super) async fn named_launcher(app: &Arc<App>, asked: &str, said: &str, among: &[(LauncherId, String)]) -> Result<Option<LauncherId>, String> {
    let prompt = Followup {
        before: format!("The user wanted a new coding agent started, and was asked: \"{asked}\" The choices:"),
        choices: among.iter().map(|(_, n)| n.clone()).collect(),
        said,
        which: "with which choice",
        names: "one (speech may write a name apart or misspell it)",
        new_message: "asks for other work or says something of its own",
        even: "",
        form: PICK_ONE,
        fields: NONE_PICKED,
    }
    .question();
    let picked: Picked = judge::ask_for(&app.settings, prompt).await?;
    Ok(judge::listed(picked.number, among).map(|(id, _)| id.clone()))
}

/// The question when the place a new agent is for is not known.
/// A few are read out; more than that, and he is asked for its name.
fn which_project(projects: &[Place]) -> String {
    match projects {
        few @ [_, _] | few @ [_, _, _] => format!("Which project is that for? {}.", either(&few.iter().map(|p| p.name.as_str()).collect::<Vec<_>>())),
        _ => "Which project is that for? Say its name.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn several_launchers_and_none_usual_is_a_question_whose_idea_waits_for_his_answer() {
        let app = crate::tower::http::tests::app_with("which-launcher", serde_json::json!({ "launcher": "mine", "launchers": {
            "mine": { "harness": "tool-one", "argv": ["true"] },
            "c": { "harness": "tool-three", "argv": ["true"], "models": { "Nova": "nova-c" } },
            "d": { "harness": "tool-four", "argv": ["true"], "models": { "Nova": "nova-d" } },
        } }));
        let (c, d) = (LauncherId::new("c"), LauncherId::new("d"));
        let offer = |l: &LauncherId, id: &str| launch::Offered { launcher: l.clone(), choice: airband_core::tools::Choice { id: id.into(), name: "Nova".into() } };
        let place = Place { name: "shop".into(), folder: std::env::temp_dir().display().to_string() };
        let idea = Idea { project: Some(place.clone()), model: Some(Pick::Heard(launch::Heard { offered: vec![offer(&d, "nova-d"), offer(&c, "nova-c")] })), task: "tidy it".into(), ..Idea::default() };
        let reply = start(&app, "radio", "tidy it on nova", idea.clone(), std::slice::from_ref(&place), None).await;
        assert_eq!(reply.say, "Which should start it on Nova: c or d?");
        assert!(reply.listen);
        let question = reply.question.expect("a question he can answer");
        let held = app.change().call("radio").unstarted_for(Some(question.as_str())).expect("the idea waits");
        assert_eq!((held.place, held.idea, held.among), (place, idea, vec![(c, "c".to_string()), (d, "d".to_string())]));
    }

    #[test]
    fn a_few_projects_are_read_out_and_more_are_asked_for_by_name() {
        let places = |names: &[&str]| names.iter().map(|n| Place { name: n.to_string(), folder: format!("/w/{n}") }).collect::<Vec<_>>();
        assert_eq!(which_project(&places(&["shop", "site"])), "Which project is that for? shop or site.");
        assert_eq!(which_project(&places(&["a", "b", "c", "d"])), "Which project is that for? Say its name.");
        assert_eq!(launch::what_to_do(Some("shop")), "What should it do? Say launch shop, then the task.");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn typed_launch_follow_up_questions_stay_recorded_and_answerable_from_chat() {
        let app = crate::tower::http::tests::app_on(
            "typed-launch-questions",
            serde_json::json!({ "launchers": {
                "c": { "harness": "tool-three", "argv": ["true"] },
                "d": { "harness": "tool-four", "argv": ["true"] },
            } }),
            Arc::new(crate::tower::edges::procs::FakeProcs::ending_after(Some(0))),
            None,
        );
        let dir = std::env::temp_dir().display().to_string();
        let shop = Place { name: "shop".into(), folder: dir.clone() };
        let site = Place { name: "site".into(), folder: dir };
        let chat = |id: &'static str| Some(FromChat { id, scope: None, pictures: Vec::new(), files: Vec::new() });

        // 1. "What should it do?" (empty task, no project) records both lines and accepts a card reply.
        let r = start(&app, "radio", "start an agent", Idea::default(), &[shop.clone(), site.clone()], chat("utask1")).await;
        let q_task = r.question.expect("question id for What should it do?");
        assert_eq!(r.came, airband_core::radio::Came::Done);
        assert!(r.listen);
        {
            let inner = app.read();
            let his = inner.entry("utask1").expect("typed message stays in log");
            assert!(his.his && his.full == "start an agent");
            let q = inner.entry(q_task.as_str()).expect("question card recorded");
            assert_eq!((q.from.as_str(), q.kind, q.aloud.clone()), ("airband", Some(Kind::NeedsYou), Aloud::No));
            assert!(inner.open_ids().contains(q_task.as_str()), "question card stays open");
        }
        // Replying directly to the card via `re` supplies the task and advances to "Which project is that for?".
        // Make sure `shop` and `site` are registered teams so `app.launchable()` finds them.
        {
            let mut inner = app.change();
            let _ = inner.check_in(&airband_core::agent::Agent { cwd: Some(shop.folder.clone()), ..crate::adapters::agent_with("a1", "test") });
        }
        let reply_task = on_utterance(
            &app,
            "radio",
            "fix the login bug",
            &airband_core::radio::Utterance { id: "utaskans1".into(), text: "fix the login bug".into(), re: Some(q_task.as_str().into()), ..Default::default() },
        )
        .await;
        assert!(!app.read().open_ids().contains(q_task.as_str()), "What should it do? closes once answered");
        assert!(reply_task.question.is_some(), "advances to next question: {}", reply_task.say);

        // 2. "What should I call the new project?" records both lines and dismiss clears it cleanly.
        let r_name = start(&app, "radio", "spin up an agent to build a game", Idea { task: "build a game".into(), ..Idea::default() }, &[], chat("uname1")).await;
        let q_name = r_name.question.expect("question id for NAME_IT");
        assert_eq!(r_name.came, airband_core::radio::Came::Done);
        assert!(app.read().entry("uname1").is_some());
        assert!(app.read().open_ids().contains(q_name.as_str()));
        assert!(app.change().dismiss(q_name.as_str()));
        assert!(!app.read().open_ids().contains(q_name.as_str()));
        assert!(app.read().unnamed_for_any("radio", Some(q_name.as_str()), None).is_none());

        // 3. "Which project is that for?" records clickable options for <= 4 projects, and 0-ms option tap advances.
        let r_proj = start(&app, "radio", "spin up an agent to fix tests", Idea { task: "fix tests".into(), ..Idea::default() }, &[shop.clone(), site.clone()], chat("uproj1")).await;
        let q_proj = r_proj.question.expect("question id for Which project?");
        assert_eq!(r_proj.came, airband_core::radio::Came::Done);
        assert_eq!(app.read().entry(q_proj.as_str()).unwrap().options, vec!["shop", "site"]);
        assert!(app.read().open_ids().contains(q_proj.as_str()));
        // 5 projects omits option buttons so he types or speaks the name.
        let many: Vec<Place> = ["a", "b", "c", "d", "e"].iter().map(|n| Place { name: (*n).into(), folder: format!("/w/{n}") }).collect();
        let r_many = start(&app, "radio", "spin up an agent to tidy", Idea { task: "tidy".into(), ..Idea::default() }, &many, chat("umany1")).await;
        let q_many = r_many.question.expect("question id for many projects");
        assert!(app.read().entry(q_many.as_str()).unwrap().options.is_empty());

        // 4. "Which should start it?" records clickable launcher options; tapping an option launches without a model!
        let r_which = start(&app, "radio", "spin up an agent in shop to fix tests", Idea { project: Some(shop.clone()), task: "fix tests".into(), ..Idea::default() }, std::slice::from_ref(&shop), chat("uwhich1")).await;
        let q_which = r_which.question.expect("question id for Which should start it?");
        assert_eq!(r_which.came, airband_core::radio::Came::Done);
        {
            let inner = app.read();
            assert_eq!(inner.entry("uwhich1").unwrap().full, "spin up an agent in shop to fix tests");
            let card = inner.entry(q_which.as_str()).unwrap();
            assert_eq!(card.options, vec!["c", "d"]);
            assert!(inner.open_ids().contains(q_which.as_str()));
        }
        // Tapping "Your call" on a launch question keeps it open instead of leaking "Your call." to an agent.
        let yc = on_utterance(
            &app,
            "radio",
            airband_core::routing::YOUR_CALL,
            &airband_core::radio::Utterance { id: "uyc1".into(), text: airband_core::routing::YOUR_CALL.into(), re: Some(q_which.as_str().into()), act: Some(Act::YourCall), ..Default::default() },
        )
        .await;
        assert_eq!(yc.question.as_ref().map(airband_core::ids::QuestionId::as_str), Some(q_which.as_str()));
        assert!(app.read().open_ids().contains(q_which.as_str()));

        // Tapping option 0 ("c") settles in 0 ms, launches, records the pick, and folds the question card.
        let tap = on_utterance(
            &app,
            "radio",
            "c",
            &airband_core::radio::Utterance { id: "utap1".into(), text: "c".into(), re: Some(q_which.as_str().into()), act: Some(Act::Option { index: 0 }), ..Default::default() },
        )
        .await;
        assert!(matches!(tap.effect.as_deref(), Some(Effect::Launching(_))), "{}", tap.say);
        assert_eq!(tap.came, airband_core::radio::Came::Done);
        assert!(!app.read().open_ids().contains(q_which.as_str()), "card folds once answered");
        assert_eq!(app.read().entry("utap1").unwrap().full, "c");

        // 5. Refusal (unknown tool) still keeps his typed message + airband's explanation in chat.
        let r_ref = start(&app, "radio", "start a nonexistent tool", Idea { tool: Some("no-such-tool".into()), project: Some(shop.clone()), task: "test".into(), ..Idea::default() }, std::slice::from_ref(&shop), chat("uref1")).await;
        assert_eq!(r_ref.came, airband_core::radio::Came::Done);
        assert_eq!(app.read().entry("uref1").unwrap().full, "start a nonexistent tool");
        assert!(app.read().log.iter().any(|e| e.from == "airband" && e.full == r_ref.say));

        // 6. "What should it do?" with known project + non-held launcher (NeedsTask) records both lines and holds untasked.
        let r_nt = start(&app, "radio", "start an agent in shop", Idea { project: Some(shop.clone()), ..Idea::default() }, &[shop], chat("unt1")).await;
        let q_nt = r_nt.question.expect("NeedsTask holds an answerable question");
        assert_eq!(r_nt.came, airband_core::radio::Came::Done);
        assert_eq!(app.read().entry("unt1").unwrap().full, "start an agent in shop");
        assert!(app.read().open_ids().contains(q_nt.as_str()));
    }
}
