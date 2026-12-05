//! The words of the screens about his agents ([`super::super::agent_words`]).
use super::*;

#[test]
fn a_take_over_under_way_says_so_and_one_that_failed_says_why() {
    assert_eq!(taking_over_line(None), None, "nothing asked: the row says what it always does");
    assert_eq!(taking_over_line(Some(DeskTakeOver::Taking)).as_deref(), Some("Taking over\u{2026}"));
    assert_eq!(taking_over_line(Some(DeskTakeOver::Failed { why: "Its terminal is busy.".into() })).as_deref(), Some("Its terminal is busy."));
}

#[test]
fn a_task_list_is_as_far_along_as_its_tasks_done() {
    let task = |status| AgentTask { title: "t".into(), status };
    let list = vec![task(TaskStatus::Done), task(TaskStatus::Done), task(TaskStatus::Active), task(TaskStatus::Todo)];
    assert!((tasks_share(list.clone()) - 0.5).abs() < f64::EPSILON);
    assert_eq!(tasks_done(list), "2 of 4 tasks done");
    assert!(tasks_share(Vec::new()).abs() < f64::EPSILON, "no list is not done at all, and not a division by nothing");
    assert_eq!(task_status_words(TaskStatus::Active), "in progress");
}

#[test]
fn the_words_that_name_an_agent_or_a_folder_name_it() {
    let named = agent_named("shop two".into());
    assert_eq!((named.end_title.as_str(), named.take_over_title.as_str(), named.moves_to_it.as_str()), ("End shop two?", "Take over shop two?", "shop two moves to it."));
    let folder = folder_words("~/Companies".into());
    assert_eq!((folder.new_folder_in.as_str(), folder.use_it.as_str()), ("New folder in ~/Companies", "Use ~/Companies"));
    assert_eq!(new_agent_in("shop".into()), "New agent in shop");
    // every word is there: a screen never draws an empty button
    let words = format!("{:?}", agent_words());
    assert!(!words.contains("\"\""), "{words}");
}
