//! Each test has a home of its own in a temporary folder, and a made-up release served from a server of its own
//! on this computer, signed with a throwaway key: nothing here reaches airband.dev, the real ~/.airband, or the
//! service that runs the tower.
use super::*;
use airband_core::update::{Speaks, Turned};
use std::collections::BTreeMap;
use std::io::{Read, Write};

// a throwaway key, made from a fixed seed here and nowhere else: never the release key
const SIGNER: [u8; 32] = [7; 32];
const SOMEONE_ELSE: [u8; 32] = [9; 32];

fn public(seed: &[u8; 32]) -> [u8; 32] {
    airband_core::encode::unbase64(&release::public_of(seed)).unwrap().try_into().unwrap()
}

fn home(name: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("airband-update-{name}-{}", crate::config::random_hex(6)));
    std::fs::create_dir_all(home.join(".airband").join("bin")).unwrap();
    crate::config::tests_home::set(home.clone());
    home.join(".airband")
}

/// A server on this computer answering each path with its bytes, and anything else with 404.
fn serve(files: BTreeMap<String, Vec<u8>>) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut asked = Vec::new();
            let mut byte = [0u8; 1];
            while !asked.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                asked.push(byte[0]);
            }
            let line = String::from_utf8_lossy(&asked).lines().next().unwrap_or_default().to_string();
            let path = line.split(' ').nth(1).unwrap_or_default().trim_start_matches('/').to_string();
            let (status, body) = match files.get(&path) {
                Some(b) => ("200 OK", b.clone()),
                None => ("404 Not Found", Vec::new()),
            };
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            stream.write_all(head.as_bytes()).ok();
            stream.write_all(&body).ok();
        }
    });
    base
}

/// A release's file for this system, holding each program with these bytes, made with the system's own tar.
fn archive_of(version: &str, bytes: &[u8]) -> Vec<u8> {
    let dir = std::env::temp_dir().join(format!("airband-update-pack-{}", crate::config::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    for name in programs() {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let name = archive(version);
    let mut tar = airband_io::child::command(crate::platform::tar());
    if cfg!(windows) {
        tar.args(["-a", "-c", "-f"]);
    } else {
        tar.args(["-c", "-z", "-f"]);
    }
    let out = tar.arg(dir.join(&name)).arg("-C").arg(&dir).args(programs()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let packed = std::fs::read(dir.join(&name)).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    packed
}

/// The files of a made-up release of `version`, its list signed by `signer`, with `served` as its file in place of
/// the one the list names when given.
fn release_of(version: &str, signer: &[u8; 32], served: Option<Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    use sha2::Digest;
    let packed = archive_of(version, format!("airband {version}").as_bytes());
    let name = archive(version);
    let list = release::document(release::TOWER, version, [(name.clone(), airband_core::encode::hex(&sha2::Sha256::digest(&packed)))].into()).unwrap();
    let sig = release::sign(signer, list.as_bytes());
    [(format!("{version}/release.json"), list.into_bytes()), (format!("{version}/release.json.sig"), sig.into_bytes()), (format!("{version}/{name}"), served.unwrap_or(packed))].into()
}

fn latest(version: &str) -> Vec<u8> {
    let speaks = Speaks { radio: airband_core::radio::SPEAKS.range(), agent: airband_core::agent::SPEAKS.range() };
    serde_json::to_vec(&Latest { version: version.into(), speaks: Some(speaks), rollout: None }).unwrap()
}

/// What was pulled counts only when pulled.json is signed with the release key; none there is nothing pulled.
#[test]
fn what_was_pulled_is_taken_only_when_signed_with_the_release_key() {
    let doc = rules::pulled_document(&["9.9.8".into()]).unwrap();
    let site = |signer: &[u8; 32]| Site::new(&serve([("pulled.json".to_string(), doc.clone().into_bytes()), ("pulled.json.sig".to_string(), release::sign(signer, doc.as_bytes()).into_bytes())].into()));
    assert_eq!(site(&SIGNER).pulled(Some(public(&SIGNER))), Ok(vec!["9.9.8".to_string()]));
    assert!(site(&SOMEONE_ELSE).pulled(Some(public(&SIGNER))).is_err());
    assert!(site(&SIGNER).pulled(None).is_err(), "a build without the key takes nothing back");
    assert_eq!(Site::new(&serve(BTreeMap::new())).pulled(Some(public(&SIGNER))), Ok(Vec::new()));
    let unsigned = Site::new(&serve([("pulled.json".to_string(), doc.clone().into_bytes())].into()));
    assert!(unsigned.pulled(Some(public(&SIGNER))).is_err());
}

#[test]
fn a_signed_release_is_downloaded_checked_and_unpacked() {
    let dir = home("fetch");
    let site = Site::new(&serve(release_of("9.9.9", &SIGNER, None)));
    let staged = fetch(&site, Some(public(&SIGNER)), "9.9.9", &dir.join("update/9.9.9")).unwrap();
    for name in programs() {
        assert_eq!(std::fs::read(staged.program(name)).unwrap(), b"airband 9.9.9");
    }
}

#[test]
fn a_release_signed_by_another_key_is_refused_and_nothing_is_left() {
    let dir = home("other-key");
    let site = Site::new(&serve(release_of("9.9.9", &SOMEONE_ELSE, None)));
    let into = dir.join("update/9.9.9");
    let why = fetch(&site, Some(public(&SIGNER)), "9.9.9", &into).unwrap_err();
    assert_eq!(why, release::Refused::NotSigned.to_string());
    assert!(!into.exists());
}

#[test]
fn a_file_that_is_not_the_one_signed_is_refused() {
    let dir = home("checksum");
    let other = archive_of("9.9.9", b"something else");
    let site = Site::new(&serve(release_of("9.9.9", &SIGNER, Some(other))));
    let why = fetch(&site, Some(public(&SIGNER)), "9.9.9", &dir.join("update/9.9.9")).unwrap_err();
    assert_eq!(why, release::Refused::WrongFile(archive("9.9.9")).to_string());
}

#[test]
fn a_build_with_no_key_never_takes_a_release() {
    let dir = home("no-key");
    let site = Site::new(&serve(release_of("9.9.9", &SIGNER, None)));
    let why = fetch(&site, None, "9.9.9", &dir.join("update/9.9.9")).unwrap_err();
    assert_eq!(why, release::Refused::NoKey.to_string());
    assert!(never(&dir, None).unwrap().contains("no release key"));
}

#[test]
fn an_older_version_is_never_downloaded() {
    let dir = home("downgrade");
    let mut files = release_of("0.0.1", &SIGNER, None);
    files.insert("latest.json".into(), latest("0.0.1"));
    let site = Site::new(&serve(files));
    let facts = Facts { version: "1.0.0".into(), radios: Vec::new() };
    assert!(look(&dir, &site, Some(public(&SIGNER)), &facts).unwrap().is_none());
    assert!(state(&dir).found.unwrap().contains("staying on 1.0.0"));
    assert!(!dir.join("update/0.0.1").exists());
}

#[test]
fn a_newer_version_that_would_drop_a_paired_phone_is_not_downloaded() {
    let dir = home("drop-phone");
    let mut files = release_of("9.9.9", &SIGNER, None);
    files.insert("latest.json".into(), latest("9.9.9"));
    let site = Site::new(&serve(files));
    let facts = Facts { version: "1.0.0".into(), radios: vec![("old phone".into(), airband_core::radio::SPEAKS.oldest - 1)] };
    assert!(look(&dir, &site, Some(public(&SIGNER)), &facts).unwrap().is_none());
    assert!(state(&dir).found.unwrap().contains("old phone"));
}

#[test]
fn a_newer_binary_that_does_not_run_here_is_refused_before_it_is_put_in_place() {
    let dir = home("does-not-run");
    let mut files = release_of("9.9.9", &SIGNER, None);
    files.insert("latest.json".into(), latest("9.9.9"));
    let site = Site::new(&serve(files));
    let facts = Facts { version: "1.0.0".into(), radios: Vec::new() };
    // its programs are a line of text, which no system runs
    assert!(look(&dir, &site, Some(public(&SIGNER)), &facts).unwrap().is_none());
    let found = state(&dir).found.unwrap();
    assert!(found.contains("refused it: the new binary was tried and refused"), "{found}");
    assert!(!dir.join("update/9.9.9").exists());
}

#[cfg(unix)]
#[test]
fn a_binary_that_says_another_version_is_refused_and_one_that_says_its_own_is_taken() {
    use std::os::unix::fs::PermissionsExt;
    let dir = home("runs");
    let exe = dir.join("airband-says");
    std::fs::write(&exe, "#!/bin/sh\necho '{\"version\": \"9.9.9\", \"features\": []}'\n").unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(runs(&exe, "9.9.9"), Ok(()));
    assert_eq!(runs(&exe, "9.9.8"), Err("it says it is 9.9.9".into()));
}

/// The bin folder as installed, with each program holding `bytes`.
fn installed(dir: &Path, bytes: &[u8]) -> PathBuf {
    let bin = dir.join("bin");
    for name in programs() {
        std::fs::write(bin.join(name), bytes).unwrap();
    }
    bin
}

fn staged(dir: &Path, version: &str) -> Staged {
    let folder = dir.join("update").join(version);
    std::fs::create_dir_all(&folder).unwrap();
    for name in programs() {
        std::fs::write(folder.join(name), format!("airband {version}")).unwrap();
    }
    Staged { version: version.into(), folder }
}

fn in_place(bin: &Path) -> Vec<String> {
    programs().iter().map(|n| std::fs::read_to_string(bin.join(n)).unwrap()).collect()
}

#[test]
fn an_update_is_put_in_place_with_the_one_before_kept_and_can_be_put_back() {
    let dir = home("swap");
    let bin = installed(&dir, b"airband 1.0.0");
    put_in(&bin, &staged(&dir, "1.0.1")).unwrap();
    assert!(in_place(&bin).iter().all(|p| p == "airband 1.0.1"));
    assert!(programs().iter().all(|n| std::fs::read_to_string(bin.join(previous(n))).unwrap() == "airband 1.0.0"));
    put_back(&bin).unwrap();
    assert!(in_place(&bin).iter().all(|p| p == "airband 1.0.0"));
}

#[test]
fn with_no_watcher_to_see_it_the_one_running_stays() {
    let dir = home("no-watcher");
    let bin = installed(&dir, b"airband 1.0.0");
    let why = install(&dir, &staged(&dir, "1.0.1"), "1.0.0", |_| Err("could not start".into())).unwrap_err();
    assert_eq!(why, "could not start");
    assert!(in_place(&bin).iter().all(|p| p == "airband 1.0.0"));
    assert_eq!(state(&dir).trying, None);
}

/// A world in which the new version answers, or never does, and starting the tower again is only noted.
struct World {
    answers: bool,
    restarted: std::sync::Mutex<Vec<Option<u32>>>,
    /// Whether the new version's process still runs, and how many more looks it takes to answer once it is
    /// past its first time limit (never, when none).
    runs: bool,
    answers_after: std::sync::Mutex<Option<u32>>,
}

impl Outside for World {
    fn answers(&self, _: &str) -> bool {
        let mut after = self.answers_after.lock().unwrap();
        match after.as_mut() {
            Some(0) => true,
            Some(n) => {
                *n -= 1;
                false
            }
            None => self.answers,
        }
    }
    fn restart(&self, pid: Option<u32>) {
        self.restarted.lock().unwrap().push(pid);
    }
    fn running(&self, _: u32) -> bool {
        self.runs
    }
    fn wait(&self, _: Duration) {}
}

#[test]
fn a_new_version_that_comes_up_and_answers_is_kept() {
    let dir = home("came-up");
    let bin = installed(&dir, b"airband 1.0.0");
    install(&dir, &staged(&dir, "1.0.1"), "1.0.0", |_| Ok(())).unwrap();
    on_start(&dir, "1.0.1");
    let world = World { answers: true, restarted: Default::default(), runs: false, answers_after: Default::default() };
    assert_eq!(watch(&dir, &world, Duration::from_secs(60), Duration::ZERO), Ok(Turned::Up));
    let s = state(&dir);
    assert_eq!((s.trying, s.last.map(|l| (l.from, l.to, l.turned))), (None, Some(("1.0.0".into(), "1.0.1".into(), Turned::Up))));
    assert!(in_place(&bin).iter().all(|p| p == "airband 1.0.1"));
    assert!(world.restarted.lock().unwrap().is_empty());
    assert!(said::any("updated from 1.0.0 to 1.0.1"));
}

#[test]
fn a_new_version_that_does_not_come_up_is_rolled_back_and_never_tried_again() {
    let dir = home("rolled-back");
    let bin = installed(&dir, b"airband 1.0.0");
    install(&dir, &staged(&dir, "1.0.1"), "1.0.0", |_| Ok(())).unwrap();
    // it started, and hangs: it never answers
    on_start(&dir, "1.0.1");
    let world = World { answers: false, restarted: Default::default(), runs: false, answers_after: Default::default() };
    assert_eq!(watch(&dir, &world, Duration::ZERO, Duration::ZERO), Ok(Turned::Back));
    assert!(in_place(&bin).iter().all(|p| p == "airband 1.0.0"), "the one before is back");
    assert_eq!(*world.restarted.lock().unwrap(), [Some(std::process::id())], "and the one that hung was ended and the tower started again");
    let s = state(&dir);
    assert_eq!((s.bad.as_slice(), s.trying), (["1.0.1".to_string()].as_slice(), None));
    assert!(said::any("did not come up and answer"));
    // the next look passes it over, and takes a newer one
    let here = |v: &str| rules::decide(&rules::Here { version: "1.0.0", agent_writes: 1, radios: &[], bad: &s.bad, pulled: &[], bucket: 0 }, &serde_json::from_slice(&latest(v)).unwrap());
    assert!(matches!(here("1.0.1"), Decision::Stay(rules::Stay::FailedHere(_))));
    assert!(matches!(here("1.0.2"), Decision::Install { .. }));
}

/// A tower with two hundred agents on a busy computer took four minutes to come up: it was put back after
/// three while still starting, and then ran on beside the old binary, marked bad.
#[test]
fn a_new_version_that_has_started_and_still_runs_is_given_longer_to_answer() {
    let dir = home("slow-start");
    let bin = installed(&dir, b"airband 1.0.0");
    install(&dir, &staged(&dir, "1.0.1"), "1.0.0", |_| Ok(())).unwrap();
    on_start(&dir, "1.0.1");
    // past its first limit and still running: waited for, and kept once it answers
    let world = World { answers: false, restarted: Default::default(), runs: true, answers_after: std::sync::Mutex::new(Some(3)) };
    assert_eq!(watch(&dir, &world, Duration::ZERO, Duration::from_secs(600)), Ok(Turned::Up));
    assert!(in_place(&bin).iter().all(|p| p == "airband 1.0.1"));
    assert!(world.restarted.lock().unwrap().is_empty() && state(&dir).bad.is_empty());
    assert!(said::any("has started and is not answering yet"));
}

/// One whose process has ended, or that never started, is not waited on past its first limit; nor is one that
/// still runs once the longer time is up.
#[test]
fn a_new_version_that_is_not_running_or_runs_on_unanswering_is_still_rolled_back() {
    for (name, runs, started) in [("ended", false, true), ("never-started", true, false), ("hung", true, true)] {
        let dir = home(name);
        let bin = installed(&dir, b"airband 1.0.0");
        install(&dir, &staged(&dir, "1.0.1"), "1.0.0", |_| Ok(())).unwrap();
        if started {
            on_start(&dir, "1.0.1");
        }
        let world = World { answers: false, restarted: Default::default(), runs, answers_after: Default::default() };
        // the hung one gets no longer time here, the others are given plenty and do not use it
        let more = if name == "hung" { Duration::ZERO } else { Duration::from_secs(600) };
        assert_eq!(watch(&dir, &world, Duration::ZERO, more), Ok(Turned::Back), "{name}");
        assert!(in_place(&bin).iter().all(|p| p == "airband 1.0.0"), "{name}");
    }
}

#[test]
fn a_tower_restarted_part_way_through_takes_what_runs_as_it_is() {
    let dir = home("stale");
    change_state(&dir, |s| s.trying = Some(Trying { from: "1.0.0".into(), to: "1.0.1".into(), at: 1, pid: None })).unwrap();
    on_start(&dir, "1.0.0");
    let s = state(&dir);
    assert_eq!((s.bad.as_slice(), s.trying), (["1.0.1".to_string()].as_slice(), None));
    change_state(&dir, |s| s.trying = Some(Trying { from: "1.0.0".into(), to: "1.0.2".into(), at: 1, pid: None })).unwrap();
    on_start(&dir, "1.0.2");
    assert_eq!(state(&dir).last.map(|l| l.turned), Some(Turned::Up));
}

#[test]
fn what_an_update_moved_aside_goes_when_the_tower_starts() {
    let dir = home("aside");
    let bin = installed(&dir, b"airband");
    std::fs::write(bin.join("airband.old-1a2b.exe"), b"old").unwrap();
    on_start(&dir, "1.0.0");
    assert!(!bin.join("airband.old-1a2b.exe").exists());
    assert!(bin.join(programs()[0]).exists());
}

#[test]
fn status_says_whether_it_updates_and_how_the_last_went() {
    let dir = home("status");
    change_state(&dir, |s| {
        s.checked_at = Some(0);
        s.found = Some("found 1.0.1; staying on 1.0.1: this is the current version".into());
        s.bad = vec!["1.0.0".into()];
    })
    .unwrap();
    let on = status_text(&dir, false, "1.0.1", None);
    assert!(on.contains("It updates itself") && on.contains("Last looked 1970-01-01") && on.contains("Never tried again here: 1.0.0"), "{on}");
    assert!(status_text(&dir, true, "1.0.1", None).contains("turned off"));
    assert!(status_text(&dir, false, "1.0.1", Some("this build holds no release key")).contains("no release key"));
}
