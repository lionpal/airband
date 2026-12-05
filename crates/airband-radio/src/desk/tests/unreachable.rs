//! How loudly he is told his computers cannot be reached: nothing while every one answers, a small sign while
//! another still does, and the banner only when none does.
use super::*;

/// A desk with these computers, each by name and whether it answers. Every one has been asked.
fn desk_of(computers: &[(&str, bool)]) -> Desk {
    let computers = computers
        .iter()
        .zip(1u16..)
        .map(|((name, online), port)| {
            let mut c = station(name, port, &[], Vec::new());
            c.online = *online;
            c
        })
        .collect();
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    Desk { shared: Arc::new(Shared::new(State { computers, ..State::default() }, host, crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|n| n.to_string()).collect()
}

#[test]
fn every_computer_answering_is_nothing_to_say() {
    let desk = desk_of(&[("mini", true), ("macbook", true), ("pc", true)]);
    assert_eq!(desk.view().unreachable, DeskUnreachable::Reached);
}

#[test]
fn one_of_three_away_is_the_small_sign_naming_it() {
    let desk = desk_of(&[("mini", true), ("macbook", false), ("pc", true)]);
    assert_eq!(desk.view().unreachable, DeskUnreachable::SomeAway { computers: names(&["macbook"]) });
}

#[test]
fn two_of_three_away_is_still_the_small_sign_while_one_answers() {
    let desk = desk_of(&[("mini", false), ("macbook", false), ("pc", true)]);
    assert_eq!(desk.view().unreachable, DeskUnreachable::SomeAway { computers: names(&["mini", "macbook"]) });
}

#[test]
fn all_away_is_the_banner_naming_each() {
    let desk = desk_of(&[("mini", false), ("macbook", false), ("pc", false)]);
    assert_eq!(desk.view().unreachable, DeskUnreachable::AllAway { computers: names(&["mini", "macbook", "pc"]) });
}

#[test]
fn his_only_computer_away_is_all_of_them() {
    let desk = desk_of(&[("mini", false)]);
    assert_eq!(desk.view().unreachable, DeskUnreachable::AllAway { computers: names(&["mini"]) });
}

#[test]
fn one_still_being_asked_for_the_first_time_is_connecting_not_away() {
    let desk = desk_of(&[("mini", false), ("macbook", false)]);
    desk.shared.state.lock().unwrap().computers[1].tried = false;
    // none answers yet and one is still being asked: the screens say connecting, not the banner
    assert_eq!(desk.view().unreachable, DeskUnreachable::Reached);
}

#[test]
fn no_computer_paired_is_nothing_to_say() {
    let desk = desk_of(&[]);
    assert_eq!(desk.view().unreachable, DeskUnreachable::Reached);
}
