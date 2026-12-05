//! The words name the device they are read on: the phone's stay as they were, and a computer's say "this
//! computer" ([`crate::device_words`]). Each test says its device for its own thread alone, so tests running
//! beside it keep the phone's words.
use crate::device_words::{Device, as_if};
use crate::engines::CannotRun;
use crate::link::LinkError;

/// What `words` gives on the phone and on a computer.
fn both<T>(words: impl Fn() -> T) -> (T, T) {
    (as_if(Device::Phone, &words), as_if(Device::Computer, &words))
}

#[test]
fn the_phones_systems_are_phones_and_every_other_is_a_computer() {
    let of: Vec<Device> = ["ios", "android", "macos", "windows", ""].into_iter().map(Device::of).collect();
    assert_eq!(of, [Device::Phone, Device::Phone, Device::Computer, Device::Computer, Device::Computer]);
    assert_eq!(Device::here(), Device::Phone, "with no desk opened, as in every other test, the words are the phone's");
}

#[test]
fn a_model_card_says_where_it_runs() {
    let m = airband_core::catalog::current().models.iter().find(|m| m.job == airband_core::providers::Job::Ears).expect("a listening model").clone();
    let (phone, computer) = both(|| crate::choices::model_line(&m, true, true));
    assert_eq!((phone.as_str(), computer.as_str()), ("Runs on this phone", "Runs on this computer"));
}

#[test]
fn a_model_this_device_cannot_run_says_which_device() {
    assert_eq!(both(|| CannotRun::NotHere.said()), ("This phone can't run it.", "This computer can't run it."));
    assert_eq!(both(|| CannotRun::OldSystem.said()), ("This phone can't run it until its software is updated.", "This computer can't run it until its software is updated."));
}

#[test]
fn a_computer_is_never_told_to_unlock_its_phone() {
    let (phone, computer) = both(|| crate::vault::KeyNotKept::Unread.words());
    assert_eq!(phone, "Can\u{2019}t read your keys yet. Unlock your phone and try again.");
    assert_eq!(computer, "Can\u{2019}t read your keys right now. Try again.");
    let (phone, computer) = both(super::super::pairing::links_unread);
    assert_eq!(phone, "Can\u{2019}t read your pairings yet. Unlock your phone.");
    assert!(!computer.contains("phone") && !computer.contains("Unlock"), "{computer}");
}

#[test]
fn a_pairing_to_do_again_names_this_device_and_never_two_computers_as_one() {
    let (phone, computer) = both(|| LinkError::Forgotten.told());
    assert_eq!(phone, "the relay no longer knows this phone for that computer; pair this phone again");
    assert_eq!(computer, "the relay no longer knows this computer for that one; pair this computer again");
    let (phone, computer) = both(|| super::super::unread_links(1).expect("one link unread"));
    assert_eq!(phone, "A pairing link on this phone can't be used. Pair that computer again from the computer.");
    assert_eq!(computer, "A pairing link on this computer can't be used. Pair again from the computer it links to.");
}
