//! Moving a session between computers, both ends: the computer it leaves through the one door a peer's requests
//! come in by (`inbound::answer`), and the computer it moves to through `arrive`, the two towers joined in the
//! test in place of through a relay (`outbound::in_process`). Its tool is a made-up one
//! (`adapters::move_fixture`), so no tool of his is read or written.
#![expect(clippy::disallowed_methods, reason = "a test's own throwaway folders and repos")]
use super::*;
use crate::adapters::move_fixture;
use crate::tower::http::tests::app_on;
use airband_core::peer::local::{Move, Moved};
use airband_core::peer::moving::{Ask, EndAsk, Ended, Offer, PartAnswer, PartAsk, Refused};
use airband_core::radio::wire::Endpoint;
use airband_core::relay::Call;
use std::path::{Path, PathBuf};

const SECRET: &str = "5ec0000000000000000000000000000000000000000000000000000000000007";

fn pair() -> String {
    peer::pair_of(SECRET).unwrap()
}

fn temp(what: &str) -> PathBuf {
    let at = std::env::temp_dir().join(format!("airband-moving-{what}-{}", config::random_hex(6)));
    std::fs::create_dir_all(&at).unwrap();
    at
}

/// The computer a session leaves: its processes end when asked.
fn leaving(name: &str, gives: bool) -> (Arc<App>, Arc<edges::procs::FakeProcs>) {
    let procs = Arc::new(edges::procs::FakeProcs::ending_after(Some(0)));
    let settings = serde_json::json!({ "station": name, "peers_on": true, "peers_move": gives, "peers": [{ "name": format!("{name}-to"), "side": "a", "secret": SECRET }] });
    (app_on(&format!("moving-{name}"), settings, procs.clone(), None), procs)
}

/// The computer it moves to: it holds the made-up tool's agents, and reaches `from` in the test.
fn arriving(name: &str, from: &str, app: &Arc<App>) -> Arc<App> {
    outbound::in_process::link(from, app);
    let held = serde_json::json!({ "by": "lines", "fresh": [], "resume": [], "line": "{text}" });
    let settings = serde_json::json!({ "station": name, "peers_on": true, "peers": [{ "name": from, "side": "b", "secret": SECRET }], "launchers": { "mt": { "harness": move_fixture::NAME, "argv": ["true"], "held": held } } });
    app_on(&format!("moving-{name}"), settings, Arc::new(edges::procs::SystemProcs), None)
}

/// An agent of the made-up tool in a terminal of his, between turns, with its session's files.
fn session_in(app: &App, id: &str, folder: &Path, files: &[(&str, &str)]) {
    let dir = folder.join(".sessions").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let mut inner = app.change();
    let agent = airband_core::agent::Agent { cwd: Some(folder.display().to_string()), pid: Some(4242), deliver: Some(Deliver::Command { argv: vec!["true".into()] }), ..crate::adapters::agent_with(id, move_fixture::NAME) };
    inner.check_in(&agent).unwrap();
    inner.session(id).unwrap().waiting = true;
}

fn call<E: Endpoint>(body: impl serde::Serialize) -> Call {
    Call { t: now_ms(), id: config::random_hex(6), method: E::METHOD, path: E::PATH.into(), body: serde_json::to_value(body).unwrap(), schema: peer::SCHEMA.into(), presence: Default::default() }
}

async fn offer(app: &Arc<App>, from_pair: &str, agent: &str) -> Offer {
    let (status, body) = inbound::answer(app, from_pair, &call::<moving::at::Move>(Ask { agent: agent.into(), workspace: false })).await;
    assert_eq!(status, 200);
    serde_json::from_value(body).unwrap()
}

fn offered(o: Offer) -> moving::Offered {
    match o {
        Offer::Offered(o) => *o,
        Offer::Refused { why } => panic!("refused: {why:?}"),
    }
}

async fn end(app: &Arc<App>, from_pair: &str, ticket: &str, done: bool) -> Ended {
    let (_, body) = inbound::answer(app, from_pair, &call::<moving::at::End>(EndAsk { ticket: ticket.into(), done, why: None })).await;
    serde_json::from_value(body).unwrap()
}

/// What was said in an agent's chat, in order.
fn said_of(app: &App, agent: &str) -> Vec<String> {
    app.read().log.iter().filter(|e| e.agent.as_deref() == Some(agent)).map(|e| e.full.clone()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_he_has_not_let_give_sessions_away_gives_none_and_says_how() {
    let (app, procs) = leaving("mac-closed", false);
    let folder = temp("closed");
    session_in(&app, "s1", &folder, &[("a.log", "hello")]);
    assert_eq!(offer(&app, &pair(), "s1").await, Offer::Refused { why: Refused::Off });
    assert!(Refused::Off.said("mac").contains("airband peers move on"));
    // he may have asked from his phone: its own chat says why it stayed, and how to let it go
    assert_eq!(said_of(&app, "s1"), [format!("Didn't move to mac-closed-to: {}", Refused::Off.said("this computer"))]);
    // as a report: chatter is left out of every chat, so as chatter he would never see it
    assert!(app.read().log.iter().filter(|e| e.agent.as_deref() == Some("s1")).all(|e| e.kind == Some(airband_core::radio::Kind::Report)));
    // a name that is no agent here says nothing, and does not learn which agents there are
    assert_eq!(offer(&app, &pair(), "nobody-here").await, Offer::Refused { why: Refused::Off });
    assert_eq!(said_of(&app, "s1").len(), 1);
    // with messages between computers off as well, the route is not answered at all
    app.settings.change(|c| c.peers_on = false).unwrap();
    let (status, _) = inbound::answer(&app, &pair(), &call::<moving::at::Move>(Ask { agent: "s1".into(), workspace: false })).await;
    assert_eq!(status, 403);
    assert!(!procs.asked_to_end.load(std::sync::atomic::Ordering::SeqCst));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_mid_turn_unknown_or_of_a_tool_that_cannot_move_is_not_offered() {
    let (app, _) = leaving("mac-refuses", true);
    let folder = temp("refuses");
    session_in(&app, "s1", &folder, &[("a.log", "x")]);
    app.change().session("s1").unwrap().waiting = false;
    assert_eq!(offer(&app, &pair(), "s1").await, Offer::Refused { why: Refused::Busy });
    assert!(matches!(offer(&app, &pair(), "nobody-here").await, Offer::Refused { why: Refused::NoSuchAgent { .. } }));
    {
        let mut inner = app.change();
        inner.check_in(&airband_core::agent::Agent { cwd: Some(folder.display().to_string()), pid: Some(7), deliver: Some(Deliver::Command { argv: vec!["true".into()] }), ..crate::adapters::agent_with("t1", "test") }).unwrap();
        inner.session("t1").unwrap().waiting = true;
    }
    assert_eq!(offer(&app, &pair(), "t1").await, Offer::Refused { why: Refused::CannotMove { harness: "test".into() } });
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_offered_is_pulled_in_parts_by_that_computer_alone_and_one_agent_is_offered_once() {
    let (app, procs) = leaving("mac-parts", true);
    let folder = temp("parts");
    let long = "z".repeat(moving::PART_MOST + 10);
    session_in(&app, "s1", &folder, &[("a.log", "hello"), ("long.log", &long)]);
    let o = offered(offer(&app, &pair(), "s1").await);
    assert_eq!(o.files.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["s1/a.log", "s1/long.log"]);
    assert_eq!(offer(&app, &pair(), "s1").await, Offer::Refused { why: Refused::Moving });
    let part = |pair: String, file: &str, at: u64| {
        let app = app.clone();
        let ask = PartAsk { ticket: o.ticket.clone(), file: file.into(), at };
        async move { serde_json::from_value::<PartAnswer>(inbound::answer(&app, &pair, &call::<moving::at::Part>(ask)).await.1).unwrap() }
    };
    let PartAnswer::Bytes { data } = part(pair(), "s1/long.log", moving::PART_MOST as u64).await else { panic!("no part") };
    assert_eq!(airband_core::encode::unbase64(&data).unwrap(), b"zzzzzzzzzz");
    // another computer's pair, a file not offered, or a part off its edge: nothing
    assert!(matches!(part("0".repeat(16), "s1/a.log", 0).await, PartAnswer::Refused { why: Refused::NoTicket }));
    assert!(matches!(part(pair(), "../secret", 0).await, PartAnswer::Refused { .. }));
    assert!(matches!(part(pair(), "s1/a.log", 3).await, PartAnswer::Refused { .. }));
    // nor can another computer end it
    assert_eq!(end(&app, &"0".repeat(16), &o.ticket, true).await, Ended::Refused { why: Refused::NoTicket });
    // let go, it stays, and can be offered again
    assert_eq!(end(&app, &pair(), &o.ticket, false).await, Ended::LetGo);
    assert!(!procs.asked_to_end.load(std::sync::atomic::Ordering::SeqCst));
    assert!(matches!(offer(&app, &pair(), "s1").await, Offer::Offered(_)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_took_a_turn_after_it_was_offered_stays_where_it_is() {
    let (app, procs) = leaving("mac-changed", true);
    let folder = temp("changed");
    session_in(&app, "s1", &folder, &[("a.log", "before")]);
    let o = offered(offer(&app, &pair(), "s1").await);
    std::fs::write(folder.join(".sessions/s1/a.log"), "before, and a turn after").unwrap();
    assert_eq!(end(&app, &pair(), &o.ticket, true).await, Ended::Refused { why: Refused::Changed });
    assert!(!procs.asked_to_end.load(std::sync::atomic::Ordering::SeqCst));
    // the ticket is spent either way
    assert_eq!(end(&app, &pair(), &o.ticket, true).await, Ended::Refused { why: Refused::NoTicket });
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_moves_whole_and_ends_there_only_once_it_is_in_place_here() {
    let (mac, procs) = leaving("mac-moves", true);
    let there = temp("there");
    session_in(&mac, "s1", &there, &[("a.log", "the whole conversation"), ("long.log", &"y".repeat(moving::PART_MOST * 2 + 1))]);
    let windows = arriving("windows-moves", "mac-moves-link", &mac);
    let here = temp("here").join("shop");
    std::fs::create_dir_all(&here).unwrap();
    let peer = windows.cfg().peers[0].clone();
    let ask = Move { from: peer::Address { computer: "mac-moves-link".into(), agent: "s1".into() }, workspace: false, into: Some(here.display().to_string()) };
    let o = offered(here::ask_for(&windows, &peer, &ask).await.unwrap());
    let arrived = here::arrive(&windows, &peer, &ask, &o).await.unwrap();
    // its files are here as they were there, and its tool was told where it worked
    assert_eq!(std::fs::read_to_string(here.join(".sessions/s1/a.log")).unwrap(), "the whole conversation");
    assert_eq!(std::fs::read(here.join(".sessions/s1/long.log")).unwrap().len(), moving::PART_MOST * 2 + 1);
    assert_eq!(std::fs::read_to_string(here.join(".sessions/s1/was")).unwrap(), there.display().to_string());
    // it is carried on with what it ran with, in the folder he named, under its own id and session
    assert_eq!((arrived.kept.id.as_str(), arrived.kept.session.as_deref(), arrived.kept.launcher.as_str()), ("s1", Some("s1"), "mt"));
    assert_eq!(arrived.kept.cwd, here.display().to_string());
    // and only then was it ended there, with a line in his chat saying where it went
    assert!(procs.asked_to_end.load(std::sync::atomic::Ordering::SeqCst));
    assert!(mac.read().log.iter().any(|e| e.full == "Moved to mac-moves-to."));
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_ends_there_when_this_computer_cannot_carry_it_on() {
    let (mac, procs) = leaving("mac-nolauncher", true);
    let there = temp("nolauncher");
    session_in(&mac, "s1", &there, &[("a.log", "x")]);
    let windows = arriving("windows-nolauncher", "mac-nolauncher-link", &mac);
    windows.settings.change(|c| c.launchers.clear()).unwrap();
    let ask = Move { from: peer::Address { computer: "mac-nolauncher-link".into(), agent: "s1".into() }, workspace: false, into: Some(there.display().to_string()) };
    match here::bring(&windows, ask).await {
        Moved::NotMoved { why, ended } => {
            assert!(!ended);
            assert!(why.contains("No launcher here"), "{why}");
        }
        moved => panic!("{moved:?}"),
    }
    assert!(!procs.asked_to_end.load(std::sync::atomic::Ordering::SeqCst));
    // its offer was let go there, and its chat there says why it stayed: it can be asked for again
    assert!(said_of(&mac, "s1").iter().any(|l| l.starts_with("Didn't move to mac-nolauncher-to: No launcher here")), "{:?}", said_of(&mac, "s1"));
    assert!(matches!(offer(&mac, &pair(), "s1").await, Offer::Offered(_)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_his_phone_asks_for_is_refused_at_once_when_this_computer_cannot_ask_and_otherwise_goes_on_after() {
    let (mac, procs) = leaving("mac-phone", true);
    let there = temp("phone");
    session_in(&mac, "s1", &there, &[("a.log", "from the phone")]);
    let windows = arriving("windows-phone", "mac-phone-link", &mac);
    let here = temp("phone-here");
    let ask = |computer: &str| Move { from: peer::Address { computer: computer.into(), agent: "s1".into() }, workspace: false, into: Some(here.display().to_string()) };
    // a computer not linked here is refused before anything is asked of any
    let why = here::bring_later(&windows, ask("the-attic")).unwrap_err();
    assert!(why.contains("No computer called the-attic") && why.contains("mac-phone-link"), "{why}");
    // nor with messages between computers off
    windows.settings.change(|c| c.peers_on = false).unwrap();
    assert_eq!(here::bring_later(&windows, ask("mac-phone-link")).unwrap_err(), crate::teammates::OFF);
    windows.settings.change(|c| c.peers_on = true).unwrap();
    // otherwise it is answered at once, and moves after: ended there, and said in its chat there
    here::bring_later(&windows, ask("MAC-PHONE-LINK")).unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !procs.asked_to_end.load(std::sync::atomic::Ordering::SeqCst) && std::time::Instant::now() < until {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(procs.asked_to_end.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(std::fs::read_to_string(here.join(".sessions/s1/a.log")).unwrap(), "from the phone");
    assert!(said_of(&mac, "s1").contains(&"Moved to mac-phone-to.".to_string()));
}

// ---- its work, through git ----

fn git(at: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "init.defaultBranch=main", "-c", "core.autocrlf=false"]).args(args).current_dir(at).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A remote, his copy there with a commit not pushed, a change not committed, a new file and an ignored one, and
/// a copy here that is behind.
fn two_copies() -> (PathBuf, PathBuf, PathBuf) {
    let root = temp("work");
    let remote = root.join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "--bare", "-q"]);
    let there = root.join("there").join("shop");
    std::fs::create_dir_all(there.parent().unwrap()).unwrap();
    git(&root, &["clone", "-q", remote.to_str().unwrap(), there.to_str().unwrap()]);
    std::fs::write(there.join("a.txt"), "one\n").unwrap();
    std::fs::write(there.join(".gitignore"), ".env\n").unwrap();
    git(&there, &["add", "-A"]);
    git(&there, &["commit", "-qm", "first"]);
    git(&there, &["push", "-q", "origin", "main"]);
    let here = root.join("here").join("shop");
    std::fs::create_dir_all(here.parent().unwrap()).unwrap();
    git(&root, &["clone", "-q", remote.to_str().unwrap(), here.to_str().unwrap()]);
    // the code under test runs git with the computer's own settings: on Windows those turn line ends as files are
    // written out, so each copy says not to, and what arrives can be compared byte for byte
    for copy in [&there, &here] {
        git(copy, &["config", "core.autocrlf", "false"]);
    }
    std::fs::write(there.join("b.txt"), "committed, not pushed\n").unwrap();
    git(&there, &["add", "-A"]);
    git(&there, &["commit", "-qm", "second"]);
    std::fs::write(there.join("a.txt"), "one, changed\n").unwrap();
    std::fs::write(there.join("new.txt"), "not added\n").unwrap();
    std::fs::write(there.join(".env"), "SECRET=1\n").unwrap();
    (root, there, here)
}

#[tokio::test(flavor = "multi_thread")]
async fn its_work_leaves_without_touching_his_index_and_arrives_in_his_clean_copy_as_it_was() {
    let (_, there, here) = two_copies();
    let app = app_on("moving-work", serde_json::json!({}), Arc::new(edges::procs::SystemProcs), None);
    let status_before = git(&there, &["status", "--porcelain"]);
    let (w, bundle) = work::pack(&app, there.to_str().unwrap(), "t1").await.unwrap();
    // his branch, index and files there are as they were, and no reference of ours is left
    assert_eq!(git(&there, &["status", "--porcelain"]), status_before);
    assert_eq!(git(&there, &["for-each-ref", "refs/airband"]), "");
    assert_eq!(w.branch.as_deref(), Some("main"));
    assert_eq!(w.head, git(&there, &["rev-parse", "HEAD"]));
    assert_ne!(w.worked, w.head);
    let bundle = bundle.expect("the commit not pushed is in a bundle");
    assert!(w.bundle.as_ref().unwrap().is(&bundle));
    let put = work::put(&app, &here, &w, Some(&bundle), "t1", "mac").await.unwrap();
    assert_eq!(put.top, here);
    assert_eq!(git(&here, &["rev-parse", "HEAD"]), w.head);
    assert_eq!(std::fs::read_to_string(here.join("a.txt")).unwrap(), "one, changed\n");
    assert_eq!(std::fs::read_to_string(here.join("new.txt")).unwrap(), "not added\n");
    // what git ignores never leaves, and what was not committed is not committed here either
    assert!(!here.join(".env").exists());
    let status = git(&here, &["status", "--porcelain"]);
    assert!(status.lines().any(|l| l.trim_start() == "M a.txt") && status.contains("?? new.txt"), "{status}");
    assert_eq!(git(&here, &["for-each-ref", "refs/airband"]), "");
}

#[tokio::test(flavor = "multi_thread")]
async fn its_work_goes_in_a_new_worktree_when_his_copy_here_has_changes_of_its_own() {
    let (_, there, here) = two_copies();
    std::fs::write(here.join("a.txt"), "his own change here\n").unwrap();
    let app = app_on("moving-worktree", serde_json::json!({}), Arc::new(edges::procs::SystemProcs), None);
    let (w, bundle) = work::pack(&app, there.to_str().unwrap(), "t2").await.unwrap();
    let put = work::put(&app, &here, &w, bundle.as_deref(), "t2", "mac").await.unwrap();
    // his change is where he left it
    assert_eq!(std::fs::read_to_string(here.join("a.txt")).unwrap(), "his own change here\n");
    assert_ne!(put.top, here);
    assert_eq!(put.top.parent(), here.parent());
    assert_eq!(git(&put.top, &["rev-parse", "--abbrev-ref", "HEAD"]), "main-moved");
    assert_eq!(std::fs::read_to_string(put.top.join("a.txt")).unwrap(), "one, changed\n");
    assert!(put.said.contains("new worktree"), "{}", put.said);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_in_no_git_project_has_no_work_to_move() {
    let app = app_on("moving-nogit", serde_json::json!({}), Arc::new(edges::procs::SystemProcs), None);
    let plain = temp("plain");
    assert_eq!(work::pack(&app, plain.to_str().unwrap(), "t3").await.err(), Some(moving::NoWorkspace::NotGit));
}
