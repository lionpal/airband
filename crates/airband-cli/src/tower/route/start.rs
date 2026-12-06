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

/// Start the new agent he asked for. Where it goes was read with his words (`understand`): a repo he asked to
/// have cloned, or a new project he named, each made in the projects folder (`new_project`); a place he named
/// or the model chose; or, with one place, that one. With several, he is asked which; with none at all, what
/// to call a new project. Either way the idea is kept for his answer.
pub(super) async fn start(app: &Arc<App>, radio: &str, text: &str, idea: Idea, projects: &[Place]) -> Reply {
    let say = |s: String, listen: bool| reply(s, listen);
    // nothing is cloned or made for an agent this computer cannot start
    if (idea.repo.is_some() || idea.name.is_some())
        && let Err(launch::Unsettled::Say(why, said)) = launch::starter(app, &idea, None)
    {
        return launch::not_launched(why, said);
    }
    let place = match (&idea.repo, &idea.name, &idea.project, projects) {
        (Some(repo), ..) => match new_project::cloned(app, repo).await {
            Ok(place) => place,
            Err(why) => return say(why, false),
        },
        (None, Some(name), None, _) => match new_project::made(app, name).await {
            Ok(place) => place,
            Err(why) => return say(why, false),
        },
        (_, _, Some(place), _) => place.clone(),
        (None, None, None, _) if idea.task.is_empty() => return say(launch::what_to_do(None), true),
        (None, None, None, []) => {
            let question = new_question();
            app.change().call(radio).hold_unnamed(Unplaced { question: question.clone(), idea });
            log(format!("← radio: {} characters → a new agent, no project yet", text.chars().count()));
            return Reply { say: NAME_IT.into(), listen: true, question: Some(question), ..Reply::default() };
        }
        (None, None, None, [only]) => only.clone(),
        (None, None, None, _) => {
            let question = new_question();
            app.change().call(radio).hold_unplaced(Unplaced { question: question.clone(), idea });
            log(format!("← radio: {} characters → a new agent, project not clear", text.chars().count()));
            return Reply { say: which_project(projects), listen: true, question: Some(question.clone()), ..Reply::default() };
        }
    };
    // several could start it and none is his usual: he is asked which, and the idea waits for his answer
    if let Err(launch::Unsettled::Which { what, among }) = launch::starter(app, &idea, None) {
        let question = new_question();
        let say = launch::Unsettled::Which { what, among: among.clone() }.words();
        // made or cloned already: what waits is an idea for that place
        let idea = Idea { project: Some(place.clone()), repo: None, name: None, ..idea };
        app.change().call(radio).hold_unstarted(Unstarted { question: question.clone(), asked: say.clone(), place, idea, among });
        log(format!("← radio: {} characters → a new agent, which launcher not clear", text.chars().count()));
        return Reply { say, listen: true, question: Some(question), ..Reply::default() };
    }
    log(format!("← radio: {} characters → launch", text.chars().count()));
    launch(app, &place, &idea).await.unwrap_or_else(|refused| refused)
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
        let reply = start(&app, "radio", "tidy it on nova", idea.clone(), std::slice::from_ref(&place)).await;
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
}
