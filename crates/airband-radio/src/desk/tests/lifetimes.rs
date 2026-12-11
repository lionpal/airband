//! How long each thing on the desk lives: a computer for as long as he is paired with it, a connection for
//! one try at reaching it. Each against stand-in towers ([`super::fake::FakeTower`]).
use super::fake::FakeTower;
use super::*;
use airband_core::radio::{Feed, wire::at};

fn link(n: u8) -> String {
    format!("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t{n}&name=computer%20{n}")
}
/// A stand-in that answers its feed as the computer called `name`.
fn tower(name: &str) -> Arc<FakeTower> {
    let t = Arc::new(FakeTower::default());
    t.answers::<at::Feed>(&Feed { station: name.into(), ..Feed::default() });
    t
}
/// A desk reaching each of these links through its own stand-in.
fn desk_with(towers: Vec<(String, Arc<FakeTower>)>) -> Desk {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    Desk::through("", host, move |l| towers.iter().find(|(k, _)| k == l).map(|(_, t)| t.clone()).unwrap_or_default())
}
fn radio_of(desk: &Desk, link: &str) -> Arc<Radio> {
    desk.shared.state.lock().unwrap().computers.iter().find(|s| s.origin.link() == Some(link)).map(|s| s.radio.clone()).unwrap()
}
/// Wait until the computer on this link has answered and said its name.
fn answered(desk: &Desk, link: &str) -> bool {
    for _ in 0..200 {
        if desk.shared.state.lock().unwrap().computers.iter().any(|s| s.origin.link() == Some(link) && s.online && !s.name.is_empty()) {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn a_computer_that_stays_paired_keeps_its_connection_when_another_is_paired() {
    let desk = desk_with(vec![(link(1), tower("studio")), (link(2), tower("laptop"))]);
    desk.set_links(vec![link(1)]);
    let first = radio_of(&desk, &link(1));
    desk.set_links(vec![link(1), link(2)]);
    let still = radio_of(&desk, &link(1));
    let count = desk.shared.state.lock().unwrap().computers.len();
    desk.stop();
    assert!(Arc::ptr_eq(&first, &still), "pairing another computer restarted the connection to this one");
    assert_eq!(count, 2);
}

#[test]
fn asking_a_computer_afresh_replaces_only_its_connection() {
    let desk = desk_with(vec![(link(1), tower("studio"))]);
    desk.set_links(vec![link(1)]);
    assert!(answered(&desk, &link(1)), "the stand-in tower was never heard");
    let before = radio_of(&desk, &link(1));
    let (old_epoch, station) = desk.shared.state.lock().unwrap().computers.first().map(|s| (s.epoch, s.id())).unwrap();
    desk.reconnect();
    let (online, name, epoch) = desk.shared.state.lock().unwrap().computers.first().map(|s| (s.online, s.name.clone(), s.epoch)).unwrap();
    let after = radio_of(&desk, &link(1));
    // the old connection's host still speaks for the outbox both connections share: a message it found no one
    // for is put to him, never dropped
    let old = ComputerHost { shared: desk.shared.clone(), station };
    old.unplaced(Outgoing::of("late".into()), None, vec![]);
    let asking = desk.shared.state.lock().unwrap().asking.as_ref().map(|a| a.message.text.clone());
    desk.stop();
    assert!(!Arc::ptr_eq(&before, &after), "it was not asked afresh");
    // one record of how requests went, for both connections: one writer of its file
    assert!(Arc::ptr_eq(&before.link.trail, &after.link.trail), "each connection kept a trail file of its own");
    assert_ne!(epoch, old_epoch);
    assert!(online && name == "studio", "what was seen of it was dropped with the old connection");
    assert_eq!(asking.as_deref(), Some("late"), "a message the tower could not place vanished after a reconnect");
}

#[test]
fn coming_back_to_the_app_asks_afresh_only_a_computer_that_has_gone_quiet() {
    let quiet = Arc::new(FakeTower::default());
    let desk = desk_with(vec![(link(1), tower("studio")), (link(2), quiet)]);
    desk.set_links(vec![link(1), link(2)]);
    assert!(answered(&desk, &link(1)));
    let (talking, silent) = (radio_of(&desk, &link(1)), radio_of(&desk, &link(2)));
    // he comes back to the app a while after these connections were made
    made_a_while_ago(&desk);
    desk.wake();
    let (talking_now, silent_now) = (radio_of(&desk, &link(1)), radio_of(&desk, &link(2)));
    desk.stop();
    assert!(Arc::ptr_eq(&talking, &talking_now), "a computer that answered a moment ago was asked afresh");
    assert!(!Arc::ptr_eq(&silent, &silent_now), "a computer that never answered was not asked afresh");
}

#[test]
fn a_computer_last_heard_before_the_phone_slept_is_asked_afresh_though_the_running_clock_counted_no_sleep() {
    let desk = desk_with(vec![(link(1), tower("studio"))]);
    desk.set_links(vec![link(1)]);
    assert!(answered(&desk, &link(1)));
    let before = radio_of(&desk, &link(1));
    // an hour in his pocket: the clock that only runs while the phone is awake still says a moment ago
    desk.shared.state.lock().unwrap().computers[0].answered_wall = Some(std::time::SystemTime::now() - Duration::from_secs(3600));
    made_a_while_ago(&desk);
    desk.wake();
    let after = radio_of(&desk, &link(1));
    desk.stop();
    assert!(!Arc::ptr_eq(&before, &after), "its request died while the phone slept, and it was left waiting on it");
}

#[test]
fn a_computer_he_unpairs_is_let_go_and_the_others_are_left_as_they_are() {
    let desk = desk_with(vec![(link(1), tower("studio")), (link(2), tower("laptop"))]);
    desk.set_links(vec![link(1), link(2)]);
    let laptop = radio_of(&desk, &link(2));
    let studio = radio_of(&desk, &link(1));
    desk.set_links(vec![link(2)]);
    let left: Vec<String> = desk.shared.state.lock().unwrap().computers.iter().filter_map(|s| s.origin.link().map(String::from)).collect();
    let still = radio_of(&desk, &link(2));
    desk.stop();
    assert_eq!(left, [link(2)]);
    assert!(Arc::ptr_eq(&laptop, &still));
    assert!(studio.stop.load(Ordering::SeqCst), "the unpaired computer's connection was not stopped");
}

/// What a tower that reads only a version newer than any this phone reads answers it.
fn newer_only() -> airband_core::radio::wire::Refusal {
    let newer = airband_core::radio::SPEAKS.newest + 1;
    airband_core::radio::wire::Refusal::OtherVersion { speaks: format!("airband.radio/{newer}"), reads: Some(airband_core::schema::Range { oldest: newer, newest: newer }), older: Some(airband_core::schema::Older::Asker) }
}

#[test]
fn a_computer_that_reads_only_an_older_version_is_followed_in_it() {
    let old = tower("studio");
    *old.reads.lock().unwrap() = Some(airband_core::schema::Range { oldest: 8, newest: 8 });
    let desk = desk_with(vec![(link(1), old.clone())]);
    desk.set_links(vec![link(1)]);
    assert!(answered(&desk, &link(1)), "a computer a version behind was not followed");
    let speaks = radio_of(&desk, &link(1)).link.speaks();
    desk.stop();
    assert_eq!(speaks, 8);
    let spoken = old.spoken.lock().unwrap().clone();
    // asked in the newest first (by each request already on its way), then in 8 from then on
    let newest = airband_core::radio::SPEAKS.newest;
    assert_eq!((spoken.first(), spoken.last()), (Some(&newest), Some(&8)), "{spoken:?}");
    let first_eight = spoken.iter().position(|v| *v == 8).unwrap();
    assert!(spoken[first_eight..].iter().filter(|v| **v == newest).count() <= 3, "{spoken:?}");
}

#[test]
fn a_computer_older_than_this_app_says_to_update_airband_on_it_by_its_name() {
    // a tower older than version 9 says only the one version it speaks
    let older = airband_core::radio::SPEAKS.oldest - 1;
    let refusing = Arc::new(FakeTower::default());
    refusing.refuses::<at::Feed>(426, &airband_core::radio::wire::Refusal::OtherVersion { speaks: format!("airband.radio/{older}"), reads: None, older: None });
    let desk = desk_with(vec![(link(1), refusing)]);
    desk.set_links(vec![link(1)]);
    let mut view = looked(&desk, None, None);
    for _ in 0..300 {
        if !view.update.is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
        view = looked(&desk, None, None);
    }
    let id = desk.shared.state.lock().unwrap().computers[0].id().to_string();
    desk.stop();
    assert_eq!(view.update, [DeskUpdate { computer: id, update: Update::Computer }]);
    assert_eq!(view.cannot_reach, "Update airband on computer 1.");
}

#[test]
fn a_computer_that_refuses_this_phone_is_told_by_what_it_said_and_the_others_are_not() {
    let refusing = Arc::new(FakeTower::default());
    refusing.refuses::<at::Feed>(426, &newer_only());
    let desk = desk_with(vec![(link(1), tower("studio")), (link(2), refusing.clone())]);
    desk.set_links(vec![link(1), link(2)]);
    assert!(answered(&desk, &link(1)));
    let mut away = DeskUnreachable::Reached;
    for _ in 0..300 {
        away = looked(&desk, None, None).unreachable;
        if away != DeskUnreachable::Reached {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let asked = refusing.asked_on::<at::Feed>();
    let DeskView { cannot_reach: told, update, .. } = looked(&desk, None, None);
    let id = desk.shared.state.lock().unwrap().computers[1].id().to_string();
    desk.stop();
    assert!(asked >= 1, "the refusing computer was not asked through its own connection");
    assert_eq!(away, DeskUnreachable::SomeAway { computers: vec!["computer 2".into()] }, "only the computer that refused is out of reach");
    // he is told what it said, not that it cannot be reached
    assert_eq!(told, "Update the app to reach computer 2.");
    assert_eq!(update, [DeskUpdate { computer: id, update: Update::App }]);
}

#[test]
fn a_computer_that_refuses_this_phone_is_not_asked_again_until_something_changes_and_then_is() {
    // a refusal for good is not asked again every 300 ms; his asking afresh is a new try
    let refusing = Arc::new(FakeTower::default());
    refusing.refuses::<at::Feed>(426, &newer_only());
    let desk = desk_with(vec![(link(1), refusing.clone())]);
    desk.set_links(vec![link(1)]);
    let refused = || desk.shared.state.lock().unwrap().computers.iter().any(|s| s.refused.is_some());
    for _ in 0..300 {
        if refused() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let was_refused = refused();
    thread::sleep(Duration::from_millis(700));
    let once = refusing.asked_on::<at::Feed>();
    // what needs the computer says what it said, not that it is out of reach
    let folders = desk.station_radio(None);
    desk.reconnect();
    let mut again = once;
    for _ in 0..300 {
        again = refusing.asked_on::<at::Feed>();
        if again > once {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    desk.stop();
    assert!(was_refused);
    assert_eq!(once, 1, "a computer that refused this phone was asked again with nothing changed");
    assert_eq!(again, 2, "asking afresh did not ask it again");
    assert_eq!(folders.err(), Some(RadioError::Told { reason: crate::link::LinkError::NoCommonVersion(Some(airband_core::schema::Older::Asker)).said() }));
}

#[test]
fn one_computer_paired_by_two_links_is_two_entries_with_names_of_their_own() {
    // made at once with one secret, through the relay and straight on its network
    let secret = "ab".repeat(32);
    let relay = Pairing::Relay { relay: "https://relay.example".into(), secret: secret.clone() }.link("Mac", "").unwrap();
    let near = Pairing::Near { at: vec!["http://192.168.1.20:7373".into()], secret }.link("Mac", "").unwrap();
    assert_ne!(station_id(&relay), station_id(&near));
    // the relay link keeps the name a notification from that computer gives
    assert_eq!(station_id(&relay).to_string(), Keys::derive(&"ab".repeat(32)).unwrap().channel);
}

#[test]
fn a_team_that_has_gone_is_let_go_of_and_one_just_made_stays_open_until_its_first_agent() {
    let desk = desk_with(vec![(link(1), tower("studio"))]);
    desk.set_links(vec![link(1)]);
    assert!(answered(&desk, &link(1)), "the stand-in tower was never heard");
    desk.look(Some("gone-room".into()), Some("gone-agent".into()));
    desk.shown();
    let gone = desk.view().focus;
    desk.shared.state.lock().unwrap().focus = Focus { room: Some("made-room".into()), agent: None, made: Some("made-room".into()) };
    desk.shown();
    let made = desk.view().focus;
    desk.look(None, None);
    desk.shown();
    let after = desk.view().focus;
    let still_made = desk.shared.state.lock().unwrap().focus.made.clone();
    desk.stop();
    assert_eq!(gone, DeskFocus::default(), "a team no computer has is let go of");
    assert_eq!(made.room.as_deref(), Some("made-room"), "a team he has just made stays open while it waits for its first agent");
    assert_eq!(after, DeskFocus::default());
    assert_eq!(still_made.as_deref(), Some("made-room"), "looking elsewhere does not forget the team waiting for its agent");
}

#[test]
fn each_computer_is_drawn_as_the_shape_its_model_is_and_unknown_when_no_row_lists_it() {
    let with_model = |n: u8, model: &str| format!("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t{n}&model={model}&name=computer%20{n}");
    let (mini, laptop, unlisted, none) = (with_model(1, "Mac16%2C10"), with_model(2, "MacBookPro18%2C3"), with_model(3, "Mac99%2C1"), link(4));
    // the fourth says its model only in its feed
    let told = Arc::new(FakeTower::default());
    told.answers::<at::Feed>(&Feed { station: "studio".into(), model: "Mac13,1".into(), ..Feed::default() });
    let desk = desk_with(vec![(mini.clone(), tower("mini")), (laptop.clone(), tower("laptop")), (unlisted.clone(), tower("new")), (none.clone(), Arc::new(FakeTower::default()))]);
    desk.set_links(vec![mini.clone(), laptop.clone(), unlisted.clone(), none.clone()]);
    let shapes = |desk: &Desk| desk.view().stations.into_iter().map(|c| c.shape).collect::<Vec<_>>();
    assert_eq!(shapes(&desk), [MachineShape::Mini, MachineShape::Laptop, MachineShape::Unknown, MachineShape::Unknown]);
    desk.stop();
    // what the feed says it is, once it answers
    let desk = desk_with(vec![(none.clone(), told)]);
    desk.set_links(vec![none.clone()]);
    assert!(answered(&desk, &none), "the stand-in tower was never heard");
    assert_eq!(shapes(&desk), [MachineShape::Studio]);
    desk.stop();
}

#[test]
fn the_default_computer_is_asked_for_only_once_every_computer_has_a_name_and_each_has_one_from_its_link() {
    // computers that do not answer: what each is called comes from its link alone, and no answer renames one
    // while the test looks
    let desk = desk_with(vec![(link(1), Arc::new(FakeTower::default())), (link(2), Arc::new(FakeTower::default()))]);
    desk.set_links(vec![link(1), link(2)]);
    let view = desk.view();
    // every computer is named from the moment it is paired: the question can be put at once
    assert!(view.stations.iter().all(|c| !c.name.trim().is_empty()), "{:?}", view.stations);
    assert!(view.choose_main);
    // were one ever without a name, he would not be asked to choose between them
    desk.shared.state.lock().unwrap().computers[1].name = String::new();
    assert!(!desk.view().choose_main);
    desk.stop();
}

#[test]
fn a_computer_is_drawn_as_his_pick_else_its_shape_else_a_plain_computer_and_his_pick_outlives_the_app() {
    let dir = temp_dir("pictures");
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let mini = "airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t1&model=Mac16%2C10&name=mini".to_string();
    let other = "airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t2&name=other".to_string();
    let pictures = |desk: &Desk| desk.view().stations.into_iter().map(|c| c.picture).collect::<Vec<_>>();
    let first = Desk::open(dir.display().to_string(), host.clone());
    first.set_links(vec![mini.clone(), other.clone()]);
    // nothing picked: its shape, and with no shape known, a plain computer
    assert_eq!(pictures(&first), [ComputerPicture::Mini, ComputerPicture::Plain]);
    // his pick, over its shape and over no shape
    let ids: Vec<String> = first.view().stations.into_iter().map(|c| c.id).collect();
    first.set_computer_picture(ids[0].clone(), ComputerPicture::Server);
    first.set_computer_picture(ids[1].clone(), ComputerPicture::Cat);
    assert_eq!(pictures(&first), [ComputerPicture::Server, ComputerPicture::Cat]);
    // the shape itself is still what the identifier says
    assert_eq!(first.view().stations[0].shape, MachineShape::Mini);
    first.stop();
    // after the app opens again
    let again = Desk::open(dir.display().to_string(), host);
    again.set_links(vec![mini, other]);
    assert_eq!(pictures(&again), [ComputerPicture::Server, ComputerPicture::Cat]);
    again.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_name_he_gives_a_computer_is_its_name_on_this_device_until_he_clears_it_and_outlives_the_app() {
    let dir = temp_dir("names");
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let mini = "airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t1&name=mini".to_string();
    let names = |desk: &Desk| desk.view().stations.into_iter().map(|c| c.name).collect::<Vec<_>>();
    let first = Desk::open(dir.display().to_string(), host.clone());
    first.set_links(vec![mini.clone()]);
    assert_eq!(names(&first), ["mini"]);
    let id = first.view().stations[0].id.clone();
    first.rename_computer(id.clone(), "  studio  ".into());
    assert_eq!(names(&first), ["studio"]);
    first.stop();
    let again = Desk::open(dir.display().to_string(), host);
    again.set_links(vec![mini]);
    assert_eq!(names(&again), ["studio"]);
    // an empty name gives it back its own
    again.rename_computer(id, String::new());
    assert_eq!(names(&again), ["mini"]);
    again.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every computer's connection was made a while ago: not the one a launch has only just made.
fn made_a_while_ago(desk: &Desk) {
    for c in &mut desk.shared.state.lock().unwrap().computers {
        c.connected = std::time::SystemTime::now() - Duration::from_secs(60);
    }
}
