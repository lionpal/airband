use super::*;
use crate::radio::AgentState;

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn speaks(radio: (u32, u32), agent: (u32, u32)) -> Option<Speaks> {
    Some(Speaks { radio: Range { oldest: radio.0, newest: radio.1 }, agent: Range { oldest: agent.0, newest: agent.1 } })
}

fn latest(version: &str) -> Latest {
    Latest { version: version.into(), speaks: speaks((8, 9), (1, 1)), rollout: None }
}

fn here(version: &str) -> Here<'static> {
    Here { version: Box::leak(version.to_string().into_boxed_str()), agent_writes: 1, radios: &[], bad: &[], pulled: &[], bucket: 50 }
}

#[test]
fn versions_are_ordered_as_semver_orders_them() {
    assert!(v("0.9.32") > v("0.9.31"));
    assert!(v("0.10.0") > v("0.9.99"), "by number, not by text");
    assert!(v("1.0.0") > v("1.0.0-rc.1"), "a release after its prereleases");
    assert!(v("1.0.0-beta.11") > v("1.0.0-beta.2"));
    assert!(v("1.0.0-beta") > v("1.0.0-alpha.9"));
    assert!(v("1.0.0-alpha.1") > v("1.0.0-alpha"));
    assert!(v("1.0.0-rc.1") > v("1.0.0-1"), "a word after a number");
    assert_eq!(v("v1.2.3+build.7"), v("1.2.3"));
    for bad in ["", "1.2", "1.2.3.4", "1.x.3", "1.2.3-", "1.2.3-a..b", "-1.2.3", "1.2.3 4"] {
        assert_eq!(Version::parse(bad), None, "{bad}");
    }
}

#[test]
fn a_newer_release_is_installed() {
    assert_eq!(decide(&here("0.9.32"), &latest("0.9.33")), Decision::Install { version: "0.9.33".into(), pulled_from: false });
}

#[test]
fn never_an_older_one_nor_the_same() {
    assert_eq!(decide(&here("0.9.33"), &latest("0.9.32")), Decision::Stay(Stay::Current));
    assert_eq!(decide(&here("0.9.33"), &latest("0.9.33")), Decision::Stay(Stay::Current));
    assert!(matches!(decide(&here("0.9.33"), &latest("latest")), Decision::Stay(Stay::Unreadable(_))));
}

#[test]
fn a_prerelease_only_when_one_runs() {
    assert_eq!(decide(&here("0.9.32"), &latest("0.9.33-beta.1")), Decision::Stay(Stay::Prerelease("0.9.33-beta.1".into())));
    assert_eq!(decide(&here("0.9.33-beta.1"), &latest("0.9.33-beta.2")), Decision::Install { version: "0.9.33-beta.2".into(), pulled_from: false });
    // and off one, onto the release
    assert_eq!(decide(&here("0.9.33-beta.2"), &latest("0.9.33")), Decision::Install { version: "0.9.33".into(), pulled_from: false });
}

#[test]
fn a_version_that_did_not_come_up_here_is_not_tried_again_until_a_newer_one() {
    let bad = ["0.9.33".to_string()];
    let h = Here { bad: &bad, ..here("0.9.32") };
    assert_eq!(decide(&h, &latest("0.9.33")), Decision::Stay(Stay::FailedHere("0.9.33".into())));
    assert!(matches!(decide(&h, &latest("0.9.34")), Decision::Install { .. }));
}

#[test]
fn a_pulled_version_is_never_installed_and_one_running_moves_back_to_the_newest_good_one() {
    let pulled = |h: Here<'static>, p: &[&str]| Here { pulled: Box::leak(p.iter().map(|p| p.to_string()).collect::<Vec<_>>().into_boxed_slice()), ..h };
    let l = latest("0.9.33");
    assert_eq!(decide(&pulled(here("0.9.32"), &["0.9.33"]), &l), Decision::Stay(Stay::Pulled("0.9.33".into())));
    // 0.9.34 was pulled, and latest.json names 0.9.33 again: a tower on 0.9.34 goes back to it
    assert_eq!(decide(&pulled(here("0.9.34"), &["0.9.34"]), &l), Decision::Install { version: "0.9.33".into(), pulled_from: true });
    // and does so before the rest of a release given out by degrees
    let mut l = latest("0.9.33");
    l.rollout = Some(0);
    assert!(matches!(decide(&pulled(here("0.9.34"), &["0.9.34"]), &l), Decision::Install { pulled_from: true, .. }));
    // one on 0.9.33 stays
    assert_eq!(decide(&pulled(here("0.9.33"), &["0.9.34"]), &l), Decision::Stay(Stay::Current));
    // nothing pulled (pulled.json is not there, or its signature did not hold): an older version is never taken
    assert_eq!(decide(&here("0.9.34"), &latest("0.9.33")), Decision::Stay(Stay::Current));
}

#[test]
fn what_was_pulled_is_read_only_when_signed_with_the_release_key_and_of_its_own_shape() {
    use crate::release::{self, Refused};
    let (seed, other) = ([7u8; 32], [8u8; 32]);
    let key: [u8; 32] = crate::encode::unbase64(&release::public_of(&seed)).unwrap().try_into().unwrap();
    let doc = pulled_document(&["0.9.34".into()]).unwrap();
    assert_eq!(open_pulled(&key, doc.as_bytes(), &release::sign(&seed, doc.as_bytes())), Ok(vec!["0.9.34".to_string()]));
    assert_eq!(open_pulled(&key, doc.as_bytes(), &release::sign(&other, doc.as_bytes())), Err(Refused::NotSigned));
    let changed = doc.replace("0.9.34", "0.9.35");
    assert_eq!(open_pulled(&key, changed.as_bytes(), &release::sign(&seed, doc.as_bytes())), Err(Refused::NotSigned));
    // a release's own signed list is not a list of what was pulled
    let list = release::document(release::TOWER, "0.9.34", [("a.tar.gz".to_string(), "0".repeat(64))].into()).unwrap();
    assert!(matches!(open_pulled(&key, list.as_bytes(), &release::sign(&seed, list.as_bytes())), Err(Refused::Unreadable(_))));
    assert_eq!(pulled_document(&["latest".into()]), None);
}

#[test]
fn a_release_that_does_not_say_what_it_speaks_is_not_taken() {
    let mut l = latest("0.9.33");
    l.speaks = None;
    assert_eq!(decide(&here("0.9.32"), &l), Decision::Stay(Stay::SpeaksUnsaid("0.9.33".into())));
}

#[test]
fn a_release_that_would_cut_off_a_paired_phone_is_not_taken() {
    let radios = [("phone".to_string(), 9), ("old iPad".to_string(), 7)];
    let h = Here { radios: &radios, ..here("0.9.32") };
    assert_eq!(decide(&h, &latest("0.9.33")), Decision::Stay(Stay::WouldDropRadio { version: "0.9.33".into(), radio: "old iPad".into(), speaks: 7 }));
    let mut l = latest("0.9.33");
    l.speaks = speaks((7, 9), (1, 1));
    assert!(matches!(decide(&h, &l), Decision::Install { .. }));
    // nor one that would not read what the hooks running now send
    l.speaks = speaks((7, 9), (2, 2));
    assert_eq!(decide(&h, &l), Decision::Stay(Stay::WouldDropHooks { version: "0.9.33".into(), writes: 1 }));
}

#[test]
fn a_release_given_out_by_degrees_reaches_the_computers_below_its_share() {
    let mut l = latest("0.9.33");
    l.rollout = Some(20);
    assert!(matches!(decide(&Here { bucket: 19, ..here("0.9.32") }, &l), Decision::Install { .. }));
    assert_eq!(decide(&Here { bucket: 20, ..here("0.9.32") }, &l), Decision::Stay(Stay::NotYet { version: "0.9.33".into(), rollout: 20 }));
    l.rollout = Some(100);
    assert!(matches!(decide(&Here { bucket: 99, ..here("0.9.32") }, &l), Decision::Install { .. }));
}

#[test]
fn latest_json_as_the_workflow_writes_it_reads_and_what_is_added_later_is_passed_over() {
    let l: Latest = serde_json::from_str(r#"{"version": "0.9.32", "speaks": {"radio": {"oldest": 8, "newest": 9}, "agent": {"oldest": 1, "newest": 1}}}"#).unwrap();
    assert_eq!(l, latest("0.9.32"));
    let l: Latest = serde_json::from_str(r#"{"version": "0.9.33", "pulled": ["0.9.31"], "rollout": 10, "something": "later"}"#).unwrap();
    // a `pulled` in latest.json, which is not signed, is passed over: only the signed pulled.json takes one back
    assert_eq!((l.rollout, l.speaks), (Some(10), None));
}

#[test]
fn the_first_look_is_soon_after_starting_and_then_about_daily() {
    let start = 1_000_000;
    for random in [0, 1, 299, 12345, u64::MAX] {
        let first = next_look(None, start, start, random);
        assert!((start + FIRST_LOOK.0..start + FIRST_LOOK.1).contains(&first), "{first}");
        let checked = start - 3600;
        let next = next_look(Some(checked), start, start, random);
        assert!((checked + LOOK_EVERY - LOOK_JITTER..checked + LOOK_EVERY + LOOK_JITTER).contains(&next), "{next}");
    }
    // a look more than a day ago is as none
    assert!(next_look(Some(start - 2 * LOOK_EVERY), start, start, 0) < start + FIRST_LOOK.1);
}

#[test]
fn the_tower_waits_while_an_agent_works_or_asks_or_he_is_on_a_call() {
    let agents = |s: &[AgentState]| s.iter().enumerate().map(|(i, s)| (format!("shop{i}"), *s)).collect::<Vec<_>>();
    assert_eq!(busy(&agents(&[AgentState::Idle, AgentState::Stalled]), false, 0, 0), None);
    assert_eq!(busy(&agents(&[AgentState::Idle, AgentState::Working]), false, 0, 0), Some(Busy::Working("shop1".into())));
    assert_eq!(busy(&agents(&[AgentState::Asking]), false, 0, 0), Some(Busy::Asking("shop0".into())));
    assert_eq!(busy(&[], true, 0, 0), Some(Busy::OnACall));
    assert_eq!(busy(&[], false, 1, 0), Some(Busy::Answering));
    // a call holds it back for a day at most
    assert_eq!(busy(&[], true, 0, CALL_WAIT_MOST - 1), Some(Busy::OnACall));
    assert_eq!(busy(&[], true, 0, CALL_WAIT_MOST), None);
    // an agent waiting on his answer, for an hour; one at work, for four (an agent keeps running through the
    // restart), so a computer whose agents never rest still takes a release
    assert_eq!(busy(&agents(&[AgentState::Asking]), false, 0, ASKING_WAIT_MOST - 1), Some(Busy::Asking("shop0".into())));
    assert_eq!(busy(&agents(&[AgentState::Asking]), false, 0, ASKING_WAIT_MOST), None);
    assert_eq!(busy(&agents(&[AgentState::Asking, AgentState::Working]), false, 0, ASKING_WAIT_MOST), Some(Busy::Working("shop1".into())));
    assert_eq!(busy(&agents(&[AgentState::Working]), false, 0, WORKING_WAIT_MOST - 1), Some(Busy::Working("shop0".into())));
    assert_eq!(busy(&agents(&[AgentState::Working]), false, 0, WORKING_WAIT_MOST), None);
}

#[test]
fn an_update_that_did_not_come_up_is_kept_as_bad_once() {
    let mut s = State { trying: Some(Trying { from: "1.0.0".into(), to: "1.0.1".into(), at: 5, pid: None }), ..State::default() };
    s.turned_back(9);
    assert_eq!((s.bad.as_slice(), s.trying.as_ref()), (["1.0.1".to_string()].as_slice(), None));
    assert_eq!(s.last.as_ref().map(|l| l.turned.clone()), Some(Turned::Back));
    s.trying = Some(Trying { from: "1.0.0".into(), to: "1.0.1".into(), at: 10, pid: None });
    s.turned_back(11);
    assert_eq!(s.bad.len(), 1);
}
