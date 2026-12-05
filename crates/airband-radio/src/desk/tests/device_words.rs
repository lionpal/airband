//! The words name the device they are read on ([`DeviceKind`], from the host as the desk opens): the phone's stay
//! as they were, and a Windows computer's say "this PC" as Windows itself does.
use crate::engines::{CannotRun, DeviceKind};

#[test]
fn a_model_card_says_where_it_runs() {
    let m = airband_core::catalog::current().models.iter().find(|m| m.job == airband_core::providers::Job::Ears).expect("a listening model").clone();
    let on = |kind| crate::choices::model_line(&m, true, true, kind);
    assert_eq!((on(DeviceKind::Phone).as_str(), on(DeviceKind::Pc).as_str()), ("Runs on this phone", "Runs on this PC"));
    assert_eq!(crate::engines::device_word(DeviceKind::Pc), "PC");
}

#[test]
fn a_model_this_device_cannot_run_says_which_device() {
    assert_eq!(CannotRun::NotHere.said(DeviceKind::Pc), "This PC can't run it.");
    assert_eq!(CannotRun::OldSystem.said(DeviceKind::Pc), "This PC can't run it until its software is updated.");
}

#[test]
fn a_pc_is_never_told_to_unlock_itself() {
    assert_eq!(crate::vault::KeyNotKept::Unread.words(DeviceKind::Phone), "Can\u{2019}t read your keys yet. Unlock your phone and try again.");
    assert_eq!(crate::vault::KeyNotKept::Unread.words(DeviceKind::Pc), "Can\u{2019}t read your keys right now. Try again.");
    assert_eq!(super::super::pairing::links_unread(DeviceKind::Phone), "Can\u{2019}t read your pairings yet. Unlock your phone.");
    let pc = super::super::pairing::links_unread(DeviceKind::Pc);
    assert!(!pc.contains("Unlock"), "{pc}");
}

#[test]
fn a_pairing_to_do_again_on_a_pc_never_names_two_computers_as_one() {
    assert_eq!(super::super::unread_links(1, DeviceKind::Phone).expect("one link unread"), "A pairing link on this phone can't be used. Pair that computer again from the computer.");
    assert_eq!(super::super::unread_links(1, DeviceKind::Pc).expect("one link unread"), "A pairing link on this PC can't be used. Pair again from the computer it links to.");
    assert_eq!(super::super::unread_links(2, DeviceKind::Mac).expect("two links unread"), "2 pairing links on this Mac can't be used. Pair each of those computers again from the computer.");
}
