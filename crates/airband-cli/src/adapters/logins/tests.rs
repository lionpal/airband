use super::*;

/// A home of this test's own, so nothing touches a real login.
fn home(name: &str) -> PathBuf {
    let h = std::env::temp_dir().join(format!("airband-logins-{name}-{}", std::process::id()));
    airband_io::files::remove_folder(&h).ok();
    airband_io::files::make_folder(&h).unwrap();
    crate::config::tests_home::set(h.clone());
    h
}

/// A Codex login for `email`, as Codex keeps it: its id token says who signed in. `n` stands for a refreshed token.
fn codex_login(email: &str, user: &str, n: u32) -> String {
    let claims = serde_json::json!({ "email": email, "https://api.openai.com/auth": { "chatgpt_user_id": user, "chatgpt_account_id": "ws" } });
    let token = format!("e30.{}.sig", airband_core::encode::base64_url(claims.to_string().as_bytes()));
    serde_json::json!({ "tokens": { "id_token": token, "refresh_token": format!("r{n}") } }).to_string()
}

fn live(h: &std::path::Path) -> String {
    std::fs::read_to_string(h.join(".codex").join("auth.json")).unwrap()
}

/// Every row that says where its tool keeps its login says it in a shape that can be read, and the tools that keep
/// one in a file or the system's store are among them.
#[test]
fn every_row_that_says_where_its_login_is_kept_can_be_read() {
    let tools = tools();
    for t in ["claude-code", "codex", "opencode", "antigravity-cli"] {
        assert!(tools.iter().any(|x| x == t), "{t}: {tools:?}");
    }
    // each is kept one way: as copies of the places it keeps its login, or by its account service
    for t in &tools {
        let s = shape(t).unwrap();
        assert!(s.kept.is_empty() == s.oauth.is_some(), "{t}");
    }
}

/// Two logins saved, each shown by its email; a switch puts the chosen one in use and keeps what the one in use
/// had refreshed to; forgetting one leaves the other, and the one in use, as they were.
#[test]
fn logins_are_kept_switched_and_forgotten_as_the_row_says() {
    let h = home("switch");
    airband_io::files::make_folder(&h.join(".codex")).unwrap();
    std::fs::write(h.join(".codex").join("auth.json"), codex_login("ada@example.com", "u-ada", 1)).unwrap();
    assert_eq!(save("codex").unwrap(), "ada@example.com");
    // signed in to another in Codex itself, and saved
    std::fs::write(h.join(".codex").join("auth.json"), codex_login("bo@example.com", "u-bo", 1)).unwrap();
    assert_eq!(save("codex").unwrap(), "bo@example.com");
    let (all, _) = list("codex", true, false, &|_| {});
    assert_eq!(all.iter().map(|a| (a.label.as_str(), a.live)).collect::<Vec<_>>(), [("ada@example.com", false), ("bo@example.com", true)]);
    // Codex refreshed bo's login since it was saved
    std::fs::write(h.join(".codex").join("auth.json"), codex_login("bo@example.com", "u-bo", 2)).unwrap();
    switch("codex", "ada@example.com").unwrap();
    assert_eq!(live(&h), codex_login("ada@example.com", "u-ada", 1));
    assert!(list("codex", true, false, &|_| {}).0.iter().any(|a| a.label == "ada@example.com" && a.live));
    // switching back gives bo's login as Codex last had it, not as it was first saved
    switch("codex", "2").unwrap();
    assert_eq!(live(&h), codex_login("bo@example.com", "u-bo", 2));
    // forgetting ada leaves bo in use
    assert_eq!(forget("codex", "ada@example.com").unwrap(), "ada@example.com");
    let (all, _) = list("codex", true, false, &|_| {});
    assert_eq!(all.iter().map(|a| (a.label.as_str(), a.live)).collect::<Vec<_>>(), [("bo@example.com", true)]);
    assert_eq!(live(&h), codex_login("bo@example.com", "u-bo", 2));
    // saved logins are kept where only he can read them, under airband's folder
    assert!(saved_dir("codex").starts_with(h.join(".airband")));
}

/// A login a tool is signed in to that airband has no copy of is found for `accounts add`, kept from what was
/// read then, and is not found again once kept; one airband keeps already is never found.
#[test]
fn a_login_signed_in_here_that_is_not_kept_is_found_and_attached_once() {
    let h = home("unattached");
    let codex = || vec!["codex".to_string()];
    assert!(unattached_of(codex()).is_empty(), "nothing signed in");
    airband_io::files::make_folder(&h.join(".codex")).unwrap();
    std::fs::write(h.join(".codex").join("auth.json"), codex_login("dee@example.com", "u-dee", 1)).unwrap();
    let mut found = unattached_of(codex());
    assert_eq!(found.iter().map(|f| (f.tool.as_str(), f.label.as_str())).collect::<Vec<_>>(), [("codex", "dee@example.com")]);
    // what was read is what is kept, even when the file changes after
    std::fs::write(h.join(".codex").join("auth.json"), codex_login("dee@example.com", "u-dee", 2)).unwrap();
    assert_eq!(attach(found.remove(0)).unwrap(), "dee@example.com");
    assert!(unattached_of(codex()).is_empty(), "kept now");
    assert_eq!(list("codex", true, false, &|_| {}).0.iter().map(|a| (a.label.as_str(), a.live)).collect::<Vec<_>>(), [("dee@example.com", true)]);
}

/// One not saved yet is said so; nothing signed in is said so too.
#[test]
fn a_login_in_use_that_is_not_saved_is_said() {
    let h = home("unsaved");
    assert!(save("codex").is_err(), "nothing signed in");
    airband_io::files::make_folder(&h.join(".codex")).unwrap();
    std::fs::write(h.join(".codex").join("auth.json"), codex_login("cy@example.com", "u-cy", 1)).unwrap();
    let (all, note) = list("codex", true, false, &|_| {});
    assert!(all.is_empty());
    assert!(note.is_some_and(|n| n.contains("save")));
}

#[test]
fn credential_store_accounts_can_be_listed_with_only_saved_metadata() {
    let h = home("credential-names");
    let tool = "antigravity-cli";
    let about = About { label: "saved account".into(), ..Default::default() };
    write_saved(tool, "one", &[], &about).unwrap();
    let (names, note) = list(tool, true, false, &|_| {});
    assert_eq!(names.len(), 1);
    assert_eq!(names[0].label, "saved account");
    assert!(note.is_none());
    airband_io::files::remove_folder(&h).ok();
}

/// Antigravity keeps its login in the credential store the way Go's keyring does, with the email it signed in as
/// beside the token: that is the name shown, not a made-up one.
#[test]
fn a_login_kept_in_the_credential_store_is_named_by_the_email_in_it() {
    let shape: Shape = serde_json::from_value(serde_json::json!({
        "kept": [{ "kind": "credential", "service": "gemini", "account": "antigravity" }],
        "label": { "file": "", "credential": "gemini", "path": ["id_token_email"] }
    })).unwrap();
    let inner = serde_json::json!({ "token": { "access_token": "a" }, "id_token_email": "him@example.com" }).to_string();
    let item = format!("go-keyring-base64:{}", airband_core::encode::base64(inner.as_bytes()));
    assert_eq!(about("antigravity-cli", &shape, &[Some(item.into_bytes())]).label, "him@example.com");
    // one it cannot read is still named, by what it holds
    assert!(about("antigravity-cli", &shape, &[Some(b"go-keyring-base64:!!".to_vec())]).label.starts_with("login "));
}

/// A tool he signs in with that has no way to only sign in is closed once its login is there, not left running.
#[cfg(unix)]
#[test]
fn a_tool_signed_in_with_is_closed_once_its_login_is_there() {
    let child = airband_io::child::command("sleep").arg("60").spawn().unwrap();
    let pid = child.id();
    let started = std::time::Instant::now();
    closed_once_signed_in(child, || true).unwrap();
    assert!(started.elapsed() < Duration::from_secs(10), "closed, not waited out");
    // SAFETY: signal 0 only asks whether the process is there
    assert_ne!(unsafe { libc::kill(pid as libc::pid_t, 0) }, 0, "it is gone");
}

/// In the tower, listing a tool's logins never reads one kept in the system's store: on a Mac that asks him on the
/// computer's screen. (Here a keychain call stops the test, as no keychain file of its own is named.) Which saved
/// login is in use is the one airband put in use last.
#[test]
fn the_tower_lists_logins_kept_in_the_system_store_without_reading_it() {
    let h = home("tower-store");
    let tool = "antigravity-cli";
    let about = About { label: "him@example.com".into(), ..Default::default() };
    write_saved(tool, "one", &[Some(b"saved".to_vec())], &about).unwrap();
    airband_io::files::write_private(&put_in_use_at(tool), "one").unwrap();
    QUIET.store(true, std::sync::atomic::Ordering::SeqCst);
    let (all, _) = list(tool, false, false, &|_| {});
    QUIET.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(all.iter().map(|a| (a.label.as_str(), a.live)).collect::<Vec<_>>(), [("him@example.com", true)]);
    airband_io::files::remove_folder(&h).ok();
}

/// Antigravity CLI keeps both legacy and unified OAuth credentials and signs in via `agy login`.
/// When both legacy and unified credentials exist, the newer unified entry supplies the label and
/// its fingerprint stays stable across token refreshes while changing when the email changes.
#[test]
fn antigravity_unified_credentials_take_precedence_and_fingerprint_by_email() {
    let agy = shape("antigravity-cli").unwrap();
    assert_eq!(agy.sign_in, ["login"]);
    assert_eq!(agy.kept.len(), 4);
    let keyring = |email: &str, tok: &str| {
        let inner = serde_json::json!({ "token": { "access_token": tok }, "id_token_email": email }).to_string();
        Some(format!("go-keyring-base64:{}", airband_core::encode::base64(inner.as_bytes())).into_bytes())
    };
    let legacy = keyring("old@example.com", "t1");
    let unified_a = keyring("new@example.com", "t2");
    let unified_a_refreshed = keyring("new@example.com", "t3");
    let unified_b = keyring("other@example.com", "t4");
    // unified wins over stale legacy; missing unified falls back to legacy
    assert_eq!(about("antigravity-cli", &agy, &[legacy.clone(), unified_a.clone(), None, None]).label, "new@example.com");
    assert_eq!(about("antigravity-cli", &agy, &[legacy.clone(), None, None, None]).label, "old@example.com");
    // label fingerprint ignores token refreshes and changes on a different account
    let fp_a = label_fingerprint("antigravity-cli", &agy, &[legacy.clone(), unified_a, None, None]);
    let fp_a_refreshed = label_fingerprint("antigravity-cli", &agy, &[legacy.clone(), unified_a_refreshed, None, None]);
    let fp_b = label_fingerprint("antigravity-cli", &agy, &[legacy, unified_b, None, None]);
    assert!(fp_a.is_some());
    assert_eq!(fp_a, fp_a_refreshed);
    assert_ne!(fp_a, fp_b);
    assert_eq!(label_fingerprint("antigravity-cli", &agy, &[Some(b"go-keyring-base64:!!".to_vec()), None, None, None]), None);
}

/// Held Antigravity chats detect an account switch through `launch_login` without touching the keychain.
#[test]
fn antigravity_launch_login_tracks_the_active_saved_account() {
    let h = home("agy-launch-login");
    let tool = "antigravity-cli";
    assert_eq!(crate::adapters::launch_login(tool), None);
    write_saved(tool, "one", &[Some(b"a".to_vec())], &About { label: "a@example.com".into(), ..Default::default() }).unwrap();
    write_saved(tool, "two", &[Some(b"b".to_vec())], &About { label: "b@example.com".into(), ..Default::default() }).unwrap();
    airband_io::files::write_private(&put_in_use_at(tool), "one").unwrap();
    let first = crate::adapters::launch_login(tool);
    airband_io::files::write_private(&put_in_use_at(tool), "two").unwrap();
    let second = crate::adapters::launch_login(tool);
    assert!(first.is_some() && second.is_some());
    assert_ne!(first, second);
    airband_io::files::remove_folder(&h).ok();
}
