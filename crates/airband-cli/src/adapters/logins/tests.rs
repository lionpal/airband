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
    let (all, _) = list("codex", true);
    assert_eq!(all.iter().map(|a| (a.label.as_str(), a.live)).collect::<Vec<_>>(), [("ada@example.com", false), ("bo@example.com", true)]);
    // Codex refreshed bo's login since it was saved
    std::fs::write(h.join(".codex").join("auth.json"), codex_login("bo@example.com", "u-bo", 2)).unwrap();
    switch("codex", "ada@example.com").unwrap();
    assert_eq!(live(&h), codex_login("ada@example.com", "u-ada", 1));
    assert!(list("codex", true).0.iter().any(|a| a.label == "ada@example.com" && a.live));
    // switching back gives bo's login as Codex last had it, not as it was first saved
    switch("codex", "2").unwrap();
    assert_eq!(live(&h), codex_login("bo@example.com", "u-bo", 2));
    // forgetting ada leaves bo in use
    assert_eq!(forget("codex", "ada@example.com").unwrap(), "ada@example.com");
    let (all, _) = list("codex", true);
    assert_eq!(all.iter().map(|a| (a.label.as_str(), a.live)).collect::<Vec<_>>(), [("bo@example.com", true)]);
    assert_eq!(live(&h), codex_login("bo@example.com", "u-bo", 2));
    // saved logins are kept where only he can read them, under airband's folder
    assert!(saved_dir("codex").starts_with(h.join(".airband")));
}

/// One not saved yet is said so; nothing signed in is said so too.
#[test]
fn a_login_in_use_that_is_not_saved_is_said() {
    let h = home("unsaved");
    assert!(save("codex").is_err(), "nothing signed in");
    airband_io::files::make_folder(&h.join(".codex")).unwrap();
    std::fs::write(h.join(".codex").join("auth.json"), codex_login("cy@example.com", "u-cy", 1)).unwrap();
    let (all, note) = list("codex", true);
    assert!(all.is_empty());
    assert!(note.is_some_and(|n| n.contains("save")));
}

#[test]
fn credential_store_accounts_can_be_listed_with_only_saved_metadata() {
    let h = home("credential-names");
    let tool = "antigravity-cli";
    let about = About { label: "saved account".into(), ..Default::default() };
    write_saved(tool, "one", &[], &about).unwrap();
    let (names, note) = list(tool, true);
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
