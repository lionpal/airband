//! The guard against a made-up tower: what it is asked is answered from a list, and no real tower, service or home
//! is touched.
use super::*;
use crate::tower::Alive;
use airband_core::update::{Last, Turned};
use std::cell::RefCell;

struct Made {
    /// What each ask is answered, in turn; when they are done, nothing is there, which ends the guard.
    says: RefCell<std::collections::VecDeque<Said>>,
    did: RefCell<Vec<String>>,
    kept: bool,
    now: u64,
    started: Option<u32>,
}

impl World for Made {
    fn ask(&self, _: Duration) -> Said {
        self.says.borrow_mut().pop_front().unwrap_or(Said::Gone)
    }
    fn trace(&self, pid: u32) -> Option<PathBuf> {
        self.did.borrow_mut().push(format!("trace {pid}"));
        None
    }
    fn restart(&self, pid: Option<u32>) {
        self.did.borrow_mut().push(format!("restart {pid:?}"));
    }
    fn started(&self) -> Option<u32> {
        self.started
    }
    fn kept(&self, _: &str) -> bool {
        self.kept
    }
    fn now(&self) -> u64 {
        self.now
    }
    fn wait(&self, _: Duration) {}
}

const NOW: u64 = 1_800_000_000;
const ME: &str = env!("CARGO_PKG_VERSION");

fn home(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("airband-guard-{name}-{}", crate::config::random_hex(6)));
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    for name in programs() {
        std::fs::write(dir.join("bin").join(name), "new").unwrap();
        std::fs::write(dir.join("bin").join(previous(name)), "old").unwrap();
    }
    dir
}
fn updated(dir: &Path, at: u64) {
    change_state(dir, |s| s.last = Some(Last { from: "0.0.1".into(), to: ME.into(), at, turned: Turned::Up })).unwrap();
}
fn here(version: &str) -> Vec<Said> {
    vec![Said::Here(Some(Alive { version: version.into(), pid: 7 }))]
}
fn silent(n: u32) -> Vec<Said> {
    vec![Said::Silent; n as usize]
}
/// A tower that answers, then hangs for as long as it takes to be started again.
fn hangs() -> Vec<Said> {
    [here(ME), silent(UNANSWERED_MOST + 1)].concat()
}
fn run(dir: &Path, says: Vec<Said>) -> Vec<String> {
    let world = Made { says: RefCell::new(says.into()), did: RefCell::default(), kept: true, now: NOW, started: None };
    guard(dir, &world).unwrap();
    world.did.into_inner()
}
fn in_place(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("bin").join(programs()[0])).unwrap()
}

#[test]
fn a_tower_that_hangs_is_started_again_and_one_that_is_only_slow_is_not() {
    let dir = home("hangs");
    assert_eq!(run(&dir, hangs()), ["trace 7", "restart Some(7)"]);
    assert_eq!(state(&dir).hung.len(), 1);
    // it answers before the last ask is over
    let slow = [here(ME), silent(UNANSWERED_MOST), here(ME), silent(UNANSWERED_MOST - 1), here(ME)].concat();
    assert!(run(&dir, slow).is_empty());
    assert_eq!(state(&dir).hung.len(), 1);
}

#[test]
fn a_tower_still_starting_is_given_minutes_and_one_that_never_answers_is_started_again() {
    let dir = home("starting");
    assert!(run(&dir, [silent(STARTING_MOST - 1), here(ME)].concat()).is_empty());
    assert_eq!(run(&dir, silent(STARTING_MOST + 1)), ["restart None"]);
    // and one started again after a hang is starting: it is not ended a second time while it comes up
    assert_eq!(run(&dir, [hangs(), silent(UNANSWERED_MOST + 1), here(ME)].concat()).len(), 2);
}

/// What went wrong on the guard's own side is never held against the tower.
#[test]
fn a_tower_the_guard_could_not_ask_is_left_alone() {
    let dir = home("unclear");
    assert!(run(&dir, [here(ME), vec![Said::Unclear; 50], here(ME)].concat()).is_empty());
    assert!(run(&dir, [here(ME), silent(UNANSWERED_MOST), vec![Said::Unclear], here(ME)].concat()).is_empty(), "nor at the last ask");
    // but it does not hide one that hangs
    assert_eq!(run(&dir, [here(ME), silent(1), vec![Said::Unclear], silent(UNANSWERED_MOST)].concat()), ["trace 7", "restart Some(7)"]);
}

/// One that never answered said which process it is when it started; a process given its number since is not it.
#[test]
fn a_tower_that_hangs_before_it_answers_is_ended_by_the_process_it_said_it_is() {
    let dir = home("which");
    let world = Made { says: RefCell::new(silent(STARTING_MOST + 1).into()), did: RefCell::default(), kept: true, now: NOW, started: Some(9) };
    guard(&dir, &world).unwrap();
    assert_eq!(world.did.into_inner(), ["trace 9", "restart Some(9)"]);
    let real = Tower { dir: dir.clone() };
    assert_eq!(real.started(), None, "none said yet");
    say_which(&dir).unwrap();
    assert_eq!(real.started(), Some(std::process::id()));
    std::fs::write(ran_path(&dir), serde_json::to_vec(&Ran { pid: std::process::id(), started: 5 }).unwrap()).unwrap();
    assert_eq!(real.started(), None);
}

#[test]
fn a_tower_stopped_on_purpose_is_never_started() {
    let dir = home("stopped");
    assert!(run(&dir, here(ME)).is_empty());
}

#[test]
fn a_second_hang_soon_after_an_update_puts_the_version_before_back_for_good() {
    let dir = home("back");
    updated(&dir, NOW - 3600);
    run(&dir, hangs());
    assert_eq!(in_place(&dir), "new", "once can be chance");
    let did = run(&dir, hangs());
    assert_eq!(in_place(&dir), "old");
    assert_eq!(did.last().unwrap(), "restart Some(7)", "started after it is put back");
    let s = state(&dir);
    assert_eq!(s.bad, [ME]);
    assert_eq!(s.last.unwrap().turned, Turned::Back);
}

#[test]
fn an_old_update_is_not_undone_and_one_with_nothing_to_go_back_to_is_only_started_again() {
    let dir = home("old-update");
    updated(&dir, NOW - 3 * 24 * 3600);
    run(&dir, [hangs(), hangs()].concat());
    assert_eq!(in_place(&dir), "new");
    updated(&dir, NOW - 3600);
    let world = Made { says: RefCell::new(hangs().into()), did: RefCell::default(), kept: false, now: NOW, started: None };
    guard(&dir, &world).unwrap();
    assert_eq!(in_place(&dir), "new");
    assert!(state(&dir).bad.is_empty());
    assert_eq!(world.did.into_inner().last().unwrap(), "restart Some(7)");
}

#[test]
fn an_update_being_tried_is_left_to_its_watcher() {
    let dir = home("trying");
    change_state(&dir, |s| s.trying = Some(Trying { from: "0.0.1".into(), to: ME.into(), at: NOW, pid: None })).unwrap();
    assert!(run(&dir, hangs()).is_empty());
}

#[test]
fn the_guard_from_before_an_update_stays_for_a_day_and_then_makes_way() {
    let dir = home("makes-way");
    updated(&dir, NOW - 3600);
    let hung_new = [here("99.0.0"), silent(UNANSWERED_MOST + 1)].concat();
    assert_eq!(run(&dir, hung_new.clone()).len(), 2, "it guards the new version");
    updated(&dir, NOW - 2 * 24 * 3600);
    assert!(run(&dir, hung_new).is_empty(), "it has ended, and the new version's own guards");
}

#[test]
fn one_guard_runs_for_a_home_at_a_time() {
    let dir = home("one");
    let held = airband_io::files::lock_now(&lock_path(&dir)).unwrap().expect("the first");
    assert!(airband_io::files::lock_now(&lock_path(&dir)).unwrap().is_none());
    assert_eq!(airband_io::files::locked(&lock_path(&dir)).unwrap(), Some(true));
    drop(held);
    assert!(airband_io::files::lock_now(&lock_path(&dir)).unwrap().is_some());
}
