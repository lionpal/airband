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

/// A desk drawn on this kind of device, with two computers' agents and a question.
fn desk_on(kind: DeviceKind) -> super::Desk {
    use super::*;
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let device = HostDevice { kind, ..HostDevice::default() };
    Desk { shared: Arc::new(Shared::new(two(), host, crate::choices::Chooser::open("", device), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() }
}

#[test]
fn a_phone_says_tap_and_a_mac_or_a_pc_says_click() {
    use super::*;
    for (kind, tap, capital) in [(DeviceKind::Phone, "tap", "Tap"), (DeviceKind::Mac, "click", "Click"), (DeviceKind::Pc, "click", "Click")] {
        let desk = desk_on(kind);
        // a line he picked: the bubble and the line above the buttons say how to let go of it
        desk.pick(Some("q1".into()));
        let composer = desk.view().composer;
        assert_eq!(composer.line, Some(format!("to shop two \u{b7} {tap} to deselect")), "{kind:?}");
        assert_eq!(composer.send_to.and_then(|s| s.undo), Some(format!("{tap} to deselect")), "{kind:?}");
        // the microphone open: how to send what he says
        desk.shared.state.lock().unwrap().mic = Mic::Open(1);
        assert_eq!(desk.view().composer.line, Some(format!("to shop two \u{b7} {tap} to send")), "{kind:?}");
        desk.pick(None);
        desk.look(None, None);
        assert_eq!(desk.view().composer.line, Some(format!("listening \u{b7} {tap} to send")), "{kind:?}");
        // still recording after the listening stopped
        desk.shared.state.lock().unwrap().recording.unheard = true;
        assert_eq!(desk.view().composer.line, Some(format!("still recording \u{b7} {tap} to send")), "{kind:?}");
        // on a call, an agent waiting on him that asked nothing that shows
        {
            let mut state = desk.shared.state.lock().unwrap();
            state.calling = true;
            state.computers[0].agents[1].state = AgentState::Asking;
        }
        let banners = desk.view().banners;
        assert!(banners.iter().any(|b| b.line == format!("{capital} to answer")), "{kind:?}: {banners:?}");
        // the desktop's line above the buttons, while the radio listens
        assert_eq!(super::super::speaking::voice_line_on(kind, None, RadioStatus::Listening, None), Some(format!("listening \u{b7} {tap} to send")), "{kind:?}");
    }
}
