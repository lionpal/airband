//! A desktop app's own notifications, as the phone's ([`super::super::alerts`]), and its words outside the window
//! ([`super::super::presence`]).
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

fn desk_away() -> (Desk, Arc<Watching>) {
    let host = Arc::new(Watching(AtomicBool::new(false)));
    let desk = Desk { shared: Arc::new(Shared::new(two(), host.clone(), crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() };
    (desk, host)
}

/// A line arrives on the first computer: its id, when, who said it, and whether it needs him, is news.
fn arrive(desk: &Desk, id: &str, seq: u64, from: &str, needs: bool, news: bool) {
    let mut state = desk.shared.state.lock().unwrap();
    let mut m = msg(id, seq, from, if from.starts_with("shop") { "shop" } else { "backoffice" }, needs);
    m.news = news;
    let shop = &mut state.computers[0];
    if needs {
        shop.open.insert(id.into());
    }
    shop.messages.push(m);
    state.changed();
}

fn shown(alerts: &DeskAlerts) -> Vec<(&str, &str, bool)> {
    alerts.show.iter().map(|a| (a.message.as_str(), a.title.as_str(), a.replacing)).collect()
}

#[test]
fn a_report_that_is_news_is_told_once_and_taken_down_when_it_stops_being_news() {
    let (desk, _) = desk_away();
    assert_eq!(desk.alerts(desk.view().rooms), DeskAlerts::default(), "what was news when the app opened is not told of");

    arrive(&desk, "r1", 7, "backoffice login fix", false, true);
    let told = desk.alerts(desk.view().rooms);
    assert_eq!(shown(&told), [("r1", "backoffice login fix", false)], "a report is told under its agent's name");
    let a = &told.show[0];
    assert_eq!((a.level, a.thread.as_str(), a.tag.as_str()), (NoticeLevel::Active, "backoffice login fix", "r1"), "grouped by its agent, under the line's tag");
    assert!(!a.badge.is_empty() && !a.room.is_empty());
    assert!(a.toast.reply.is_some(), "it can be answered in his own words");
    assert_eq!(desk.alerts(desk.view().rooms), DeskAlerts::default(), "told once");

    // the tower says it is no longer news: it comes down, and nothing takes its place
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers[0].messages.iter_mut().find(|m| m.id == "r1").unwrap().news = false;
        state.changed();
    }
    let gone = desk.alerts(desk.view().rooms);
    assert!(gone.show.is_empty());
    assert_eq!(gone.withdraw, ["r1"]);
    assert_eq!(desk.alerts(desk.view().rooms), DeskAlerts::default(), "taken down once");
}

#[test]
fn chatter_his_own_words_and_what_he_has_read_are_never_told() {
    let (desk, host) = desk_away();
    desk.alerts(desk.view().rooms);
    arrive(&desk, "c1", 7, "backoffice login fix", false, false);
    arrive(&desk, "h1", 8, "you", false, true);
    assert_eq!(desk.alerts(desk.view().rooms), DeskAlerts::default());

    arrive(&desk, "r2", 9, "backoffice login fix", false, true);
    // he read the agent's chat before the app asked: it is not news to him
    host.0.store(true, Ordering::SeqCst);
    looked(&desk, None, Some("backoffice login fix".into()));
    host.0.store(false, Ordering::SeqCst);
    assert!(desk.alerts(desk.view().rooms).show.is_empty());
}

#[test]
fn a_question_that_holds_an_agent_breaks_through_and_goes_when_he_answers_it() {
    let (desk, _) = desk_away();
    desk.alerts(desk.view().rooms);
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers[0].agents.iter_mut().find(|a| a.id == "shop two").unwrap().state = AgentState::Asking;
        state.changed();
    }
    arrive(&desk, "q9", 9, "shop two", true, true);
    let told = desk.alerts(desk.view().rooms);
    assert_eq!(shown(&told), [("q9", "shop two needs you", false)]);
    assert_eq!(told.show[0].level, NoticeLevel::TimeSensitive, "an agent is held waiting on him");

    // answered: no longer open, no longer news
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers[0].open.remove("q9");
        state.computers[0].messages.iter_mut().find(|m| m.id == "q9").unwrap().news = false;
        state.changed();
    }
    assert_eq!(desk.alerts(desk.view().rooms).withdraw, ["q9"]);
}

#[test]
fn newer_words_for_a_line_shown_take_its_place_quietly() {
    let (desk, _) = desk_away();
    desk.alerts(desk.view().rooms);
    arrive(&desk, "r3", 7, "backoffice login fix", false, true);
    desk.alerts(desk.view().rooms);
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers[0].messages.iter_mut().find(|m| m.id == "r3").unwrap().text = "The login fix is in.".into();
        state.changed();
    }
    let again = desk.alerts(desk.view().rooms);
    assert_eq!(shown(&again), [("r3", "backoffice login fix", true)]);
    assert_eq!((again.show[0].level, again.show[0].body.as_str(), again.show[0].tag.as_str()), (NoticeLevel::Passive, "The login fix is in.", "r3"));
}

#[test]
fn while_he_looks_at_the_app_nothing_is_told_and_on_a_call_only_what_needs_him() {
    let (desk, host) = desk_away();
    desk.alerts(desk.view().rooms);
    host.0.store(true, Ordering::SeqCst);
    arrive(&desk, "r4", 7, "backoffice login fix", false, true);
    assert!(desk.alerts(desk.view().rooms).show.is_empty());
    host.0.store(false, Ordering::SeqCst);
    assert!(desk.alerts(desk.view().rooms).show.is_empty(), "what was on his screen is not told of later");

    // on a call a report is read out: only a question is told
    desk.shared.state.lock().unwrap().calling = true;
    arrive(&desk, "r5", 8, "backoffice login fix", false, true);
    arrive(&desk, "q5", 9, "shop two", true, true);
    assert_eq!(shown(&desk.alerts(desk.view().rooms)), [("q5", "shop two needs you", false)]);
}

#[test]
fn a_tag_fits_what_any_system_keeps() {
    assert_eq!(notice_tag("short".into()), "short");
    let long = format!("{}end", "x".repeat(100));
    let tag = notice_tag(long);
    assert_eq!(tag.chars().count(), 64);
    assert!(tag.ends_with("end"), "the end of an id tells it apart");
}

#[test]
fn a_banner_says_who_needs_him_and_how_many_more_and_answers_that_agent() {
    let banner = DeskBanner { agent: "shop two".into(), callsign: "Shop 2".into(), badge: "S2".into(), line: "Ship it?".into() };
    let one = banner_notice(banner.clone(), 1);
    assert_eq!((one.title.as_str(), one.body.as_str(), one.answer.as_str()), ("Shop 2 needs you", "Ship it?", "Answer"));
    assert_eq!(opened_with(one.address), OpenedWith::Answer { agent: Some("shop two".into()) }, "the address answers that agent");
    assert_eq!(banner_notice(banner, 3).title, "Shop 2 needs you, and 2 more");
    assert_eq!(opened_with(talk_address()), OpenedWith::Talk);
    assert_eq!(opened_with(answer_address("a b&c".into())), OpenedWith::Answer { agent: Some("a b&c".into()) }, "any id comes through");
    assert_eq!(tray_words(0), "airband");
    assert!(tray_words(2).starts_with("airband \u{b7} 2"));
    let words = presence_words("Ctrl+Shift+Space".into());
    assert_eq!(words.talk, label_words(ButtonWords::Talk));
    assert!(words.talk_anywhere.contains("Ctrl+Shift+Space"));
}
