//! Every test here keeps logins in memory and uses an in-process stub prober: no keychain item,
//! user file, real CLI subprocess, or provider service is ever touched.
use super::*;
use serde_json::json;
use std::sync::{Arc, Mutex};
use vault::{Item, Vault as _};

const TOOL: &str = "claude-code";

fn row() -> super::Service {
    crate::adapters::logins::shape(TOOL).and_then(|s| s.oauth).expect("claude-code keeps its logins via oauth shape")
}

fn live_item() -> Item {
    Item::Keychain("live".into())
}

#[derive(Default)]
struct ProbeLog {
    calls: Vec<(bool, bool)>, // (is_isolated, force_turn)
    answer: Option<Result<Vec<Limit>, String>>,
    /// If set, simulates `claude` rotating tokens in the isolated probe directory.
    rotate_to: Option<Value>,
}

struct Folder(PathBuf);
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Bench {
    here: Here,
    log: Arc<Mutex<ProbeLog>>,
    _dir: Folder,
}

fn bench(log: ProbeLog) -> Bench {
    let log = Arc::new(Mutex::new(log));
    let dir = std::env::temp_dir().join(format!(
        "airband-accounts-{}-{}",
        std::process::id(),
        sha8(&format!("{:?}{}", std::thread::current().id(), airband_core::clock::now_ms()))
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("account-file.json"), "{}").unwrap();
    let log_for_probe = log.clone();
    let probe_vault = Arc::new(vault::Memory::default());
    let pv = probe_vault.clone();
    let o = row();
    let o_clone = o.clone();
    let here = Here {
        tool: TOOL.into(),
        o,
        vault: Box::new(SharedMemory(probe_vault)),
        dir: dir.join("airband"),
        usage_dir: dir.join("usage"),
        station: "test-box".into(),
        account_file: dir.join("account-file.json"),
        live: live_item(),
        user: Ok("me".into()),
        probe: Box::new(move |cfg_dir, force_turn| {
            let mut l = log_for_probe.lock().unwrap();
            l.calls.push((cfg_dir.is_some(), force_turn));
            if let (Some(tmp), Some(rotated)) = (cfg_dir, l.rotate_to.clone()) {
                let item = if cfg!(target_os = "macos") {
                    login_item(TOOL, &o_clone, Some(tmp))
                } else {
                    Item::LoginIn(tmp.to_path_buf())
                };
                let _ = pv.write(&item, "me", &json!({ "claudeAiOauth": rotated }).to_string());
            }
            l.answer.clone().unwrap_or_else(|| Ok(vec![Limit { name: "week".into(), used: 0.10, resets_at: Some(airband_core::clock::now_ms() + 3_600_000) }]))
        }),
        auth_email: Box::new(|| None),
    };
    Bench { here, log, _dir: Folder(dir) }
}

struct SharedMemory(Arc<vault::Memory>);
impl vault::Vault for SharedMemory {
    fn read(&self, item: &Item, account: &str) -> vault::Res<Option<String>> {
        self.0.read(item, account)
    }
    fn write(&self, item: &Item, account: &str, data: &str) -> vault::Res<()> {
        self.0.write(item, account, data)
    }
    fn delete(&self, item: &Item, account: &str) -> vault::Res<()> {
        self.0.delete(item, account)
    }
}

fn login(access: &str, refresh: &str, fresh: bool) -> Value {
    let at = airband_core::clock::now_ms() as i64 + if fresh { 3_600_000 } else { -60_000 };
    json!({ "accessToken": access, "refreshToken": refresh, "expiresAt": at })
}

fn put_live(b: &Bench, email: &str, oauth: Value) {
    b.here
        .vault
        .write(&live_item(), "me", &json!({ "claudeAiOauth": oauth, "mcpOAuth": { "kept": "beside it" } }).to_string())
        .unwrap();
    let acct = json!({ "accountUuid": format!("u-{email}"), "emailAddress": email, "organizationUuid": "o-1" });
    live::set_record(&b.here.account_file, &b.here.o.account_record, &acct).unwrap();
}

fn put_saved(b: &Bench, email: &str, oauth: Value) {
    saved::keep(&b.here, email, &oauth, &json!({ "accountUuid": format!("u-{email}"), "emailAddress": email, "organizationUuid": "o-1" })).unwrap();
}

#[test]
fn save_and_switch_work_entirely_locally_preserving_other_logins() {
    let b = bench(ProbeLog::default());
    put_live(&b, "a@x", login("a-access", "r-a", true));
    assert_eq!(save_live(&b.here).unwrap(), "a@x");
    put_saved(&b, "b@x", login("b-access", "r-b", true));

    let handle = switch_in(&b.here, "b@x").unwrap();
    drop(handle);
    let live: Value = serde_json::from_str(&b.here.vault.read(&live_item(), "me").unwrap().unwrap()).unwrap();
    assert_eq!(live["claudeAiOauth"]["accessToken"], "b-access");
    assert_eq!(live["mcpOAuth"]["kept"], "beside it");
    let acct = live::oauth_account(&b.here, &b.here.account_file).unwrap();
    assert_eq!(acct["emailAddress"], "b@x");
    assert_eq!(saved::refresh_token_of(&b.here, "a@x").as_deref(), Some("r-a"));
    // Zero probe calls were needed to save or switch.
    assert!(b.log.lock().unwrap().calls.is_empty());
}

#[test]
fn list_uses_fresh_disk_cache_without_probing_and_probes_when_stale_or_expired() {
    let b = bench(ProbeLog::default());
    put_live(&b, "a@x", login("a-access", "r-a", true));
    put_saved(&b, "a@x", login("a-access", "r-a", true));
    let who = identity(&b.here, "a@x", true);
    let now = airband_core::clock::now_ms();
    // Seed a fresh cached observation (1 second old, reset in the future).
    usage_cache::record_snapshot_in(&b.here.usage_dir, TOOL, &who, "a@x", vec![Limit { name: "week".into(), used: 0.27, resets_at: Some(now + 600_000) }], now - 1_000, "peer-mac");

    let (accounts, _) = list_reporting(&b.here, false, &|_| {});
    assert_eq!(accounts.len(), 1);
    assert!((accounts[0].limits[0].used - 0.27).abs() < 1e-9);
    assert!(b.log.lock().unwrap().calls.is_empty(), "fresh cache should skip CLI probe");

    // Explicit Refresh (force_fresh = true) bypasses the fresh cache and queries the CLI right away.
    let (accounts, _) = list_reporting(&b.here, true, &|_| {});
    assert!((accounts[0].limits[0].used - 0.10).abs() < 1e-9);
    assert_eq!(b.log.lock().unwrap().calls, vec![(false, false)], "force_fresh should query CLI via fast get_usage");

    // Now seed an expired window (observed before resets_at, resets_at already passed): must trigger a force_turn Haiku reset probe!
    let _ = std::fs::remove_file(b.here.usage_dir.join("usage.json"));
    let now2 = airband_core::clock::now_ms();
    usage_cache::record_snapshot_in(&b.here.usage_dir, TOOL, &who, "a@x", vec![Limit { name: "week".into(), used: 1.0, resets_at: Some(now2 - 100) }], now2 - 600, "peer-mac");
    let (accounts, _) = list_reporting(&b.here, false, &|_| {});
    assert!((accounts[0].limits[0].used - 0.10).abs() < 1e-9);
    assert_eq!(b.log.lock().unwrap().calls, vec![(false, false), (false, true)], "expired window must trigger force_turn reset probe");
}

#[test]
fn keepalive_probes_inactive_accounts_in_isolation_and_writes_back_rotated_tokens() {
    let rotated = login("b-access-new", "r-b-new", true);
    let b = bench(ProbeLog { rotate_to: Some(rotated), ..Default::default() });
    put_live(&b, "a@x", login("a-access", "r-a", true));
    put_saved(&b, "a@x", login("a-access", "r-a", true));
    // Inactive account with an expired access token -> keepalive due with force_turn = true.
    put_saved(&b, "b@x", login("b-access-old", "r-b-old", false));

    let book = usage_cache::read_in(&b.here.usage_dir);
    assert!(keep_saved_in(&b.here, &book));
    assert_eq!(b.log.lock().unwrap().calls, vec![(true, true)], "only the inactive account should be probed in isolation");
    // Rotated tokens written by `claude` in the isolated config dir are saved back to `b@x`.
    assert_eq!(saved::refresh_token_of(&b.here, "b@x").as_deref(), Some("r-b-new"));
    // Active login untouched.
    let live: Value = serde_json::from_str(&b.here.vault.read(&live_item(), "me").unwrap().unwrap()).unwrap();
    assert_eq!(live["claudeAiOauth"]["refreshToken"], "r-a");
}

#[test]
fn probe_saved_refuses_if_saved_account_shares_live_refresh_token() {
    let b = bench(ProbeLog::default());
    put_live(&b, "a@x", login("a-access", "shared-refresh", true));
    put_saved(&b, "b@x", login("b-access", "shared-refresh", true));
    assert!(probe_saved(&b.here, "b@x", false).is_err());
    assert!(b.log.lock().unwrap().calls.is_empty());
}

#[cfg(unix)]
#[test]
fn n39_a_switch_whose_account_record_cannot_be_written_leaves_the_login_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    let b = bench(ProbeLog::default());
    put_live(&b, "a@x", login("a-access", "r-a2", true));
    put_saved(&b, "b@x", login("b-access", "r-b", true));
    let folder = b.here.account_file.parent().unwrap().to_path_buf();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    let switched = switch_in(&b.here, "b@x");
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    let live: Value = serde_json::from_str(&b.here.vault.read(&live_item(), "me").unwrap().unwrap()).unwrap();
    assert!(matches!(&switched, Err(Trouble::NotSwitched(_))), "{:?}", switched.as_ref().err());
    assert_eq!(live["claudeAiOauth"]["accessToken"], "a-access");
}

#[test]
fn the_account_file_is_known_to_hold_an_account_by_its_id_never_by_its_email() {
    let chosen = json!({"accountUuid": "person-1", "emailAddress": "a@x"});
    assert!(same_account(Some(&json!({"accountUuid": "person-1", "emailAddress": "renamed@x"})), &chosen, "accountUuid"));
    assert!(!same_account(Some(&json!({"accountUuid": "person-2", "emailAddress": "a@x"})), &chosen, "accountUuid"));
    assert!(!same_account(Some(&json!({"emailAddress": "a@x"})), &chosen, "accountUuid"));
    assert!(!same_account(None, &chosen, "accountUuid"));
}

struct Clinging(vault::Memory);
impl vault::Vault for Clinging {
    fn read(&self, item: &Item, account: &str) -> vault::Res<Option<String>> { self.0.read(item, account) }
    fn write(&self, item: &Item, account: &str, data: &str) -> vault::Res<()> { self.0.write(item, account, data) }
    fn delete(&self, _: &Item, _: &str) -> vault::Res<()> { Err("the keychain is locked".into()) }
}

#[test]
fn a_saved_login_the_keychain_will_not_delete_stays_listed() {
    let mut b = bench(ProbeLog::default());
    put_saved(&b, "a@x", login("a", "r-a", true));
    let kept = std::mem::replace(&mut b.here.vault, Box::new(vault::Memory::default()));
    let memory = vault::Memory::default();
    memory.write(&Item::Saved, "a@x", &kept.read(&Item::Saved, "a@x").unwrap().unwrap()).unwrap();
    b.here.vault = Box::new(Clinging(memory));
    assert!(saved::forget(&b.here, "a@x").is_err());
    assert_eq!(saved::resolve(&b.here, "a@x").unwrap(), "a@x");
}

struct RefreshedMeanwhile(vault::Memory, std::sync::atomic::AtomicBool);
impl vault::Vault for RefreshedMeanwhile {
    fn read(&self, item: &Item, account: &str) -> vault::Res<Option<String>> { self.0.read(item, account) }
    fn write(&self, item: &Item, account: &str, data: &str) -> vault::Res<()> {
        self.0.write(item, account, data)?;
        if *item == Item::Saved && account == "a@x" && !self.1.swap(true, std::sync::atomic::Ordering::SeqCst) {
            self.0.write(&live_item(), "me", &json!({ "claudeAiOauth": login("a-access3", "r-a3", true), "mcpOAuth": { "kept": "beside it" } }).to_string())?;
        }
        Ok(())
    }
    fn delete(&self, item: &Item, account: &str) -> vault::Res<()> { self.0.delete(item, account) }
}

#[test]
fn a_login_the_tool_refreshes_while_switching_is_the_one_kept() {
    let mut b = bench(ProbeLog::default());
    b.here.vault = Box::new(RefreshedMeanwhile(vault::Memory::default(), Default::default()));
    put_live(&b, "a@x", login("a-access", "r-a2", true));
    put_saved(&b, "b@x", login("b-access", "r-b", true));
    switch_in(&b.here, "b@x").unwrap();
    assert_eq!(saved::refresh_token_of(&b.here, "a@x").as_deref(), Some("r-a3"));
    let live: Value = serde_json::from_str(&b.here.vault.read(&live_item(), "me").unwrap().unwrap()).unwrap();
    assert_eq!(live["claudeAiOauth"]["accessToken"], "b-access");
}

#[test]
fn off_the_mac_the_live_login_is_claude_codes_own_file_and_saved_ones_are_sealed() {
    let dir = std::env::temp_dir().join(format!("airband-logins-{}", crate::config::random_hex(4)));
    let (claude, keys) = (dir.join("claude"), dir.join("keys"));
    std::fs::create_dir_all(&claude).unwrap();
    std::fs::create_dir_all(&keys).unwrap();
    crate::vault::tests_folder::set(keys);
    let files = vault::Files { sealed: dir.join("logins.sealed"), credentials_file: row().credentials_file };
    let live = Item::LoginIn(claude.clone());
    assert_eq!(files.read(&live, "me").unwrap(), None);
    files.write(&live, "me", r#"{"claudeAiOauth":{"accessToken":"at"}}"#).unwrap();
    assert_eq!(std::fs::read_to_string(claude.join(".credentials.json")).unwrap(), r#"{"claudeAiOauth":{"accessToken":"at"}}"#);
    files.write(&Item::Saved, "a@x", "SECRET-LOGIN").unwrap();
    files.write(&Item::Saved, "b@x", "SECRET-OTHER").unwrap();
    assert!(!String::from_utf8_lossy(&std::fs::read(dir.join("logins.sealed")).unwrap()).contains("SECRET"));
    assert_eq!(files.read(&Item::Saved, "a@x").unwrap().as_deref(), Some("SECRET-LOGIN"));
    files.delete(&Item::Saved, "a@x").unwrap();
    assert_eq!(files.read(&Item::Saved, "a@x").unwrap(), None);
    assert_eq!(files.read(&Item::Saved, "b@x").unwrap().as_deref(), Some("SECRET-OTHER"));
    files.delete(&live, "me").unwrap();
    assert!(!claude.join(".credentials.json").exists());
    assert!(files.read(&Item::Keychain("Claude Code-credentials".into()), "me").is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn saved_logins_from_before_versions_read_and_a_newer_builds_are_never_written_over() {
    let b = bench(ProbeLog::default());
    std::fs::create_dir_all(&b.here.dir).unwrap();
    let list = b.here.dir.join("accounts.json");
    std::fs::write(&list, r#"{"accounts":["a@x"]}"#).unwrap();
    b.here
        .vault
        .write(&Item::Saved, "a@x", &json!({ "email": "a@x", "oauthAccount": {}, "savedAt": 1, "claudeAiOauth": login("a", "r-a", true) }).to_string())
        .unwrap();
    assert_eq!(saved::index(&b.here).unwrap(), ["a@x"]);
    assert!(saved::saved(&b.here, "a@x").unwrap().is_some());
    put_saved(&b, "b@x", login("b", "r-b", true));
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&list).unwrap()).unwrap();
    assert_eq!((written["schema"].as_str(), &written["accounts"]), (Some("airband.kept.claude-code.accounts/1"), &json!(["a@x", "b@x"])));
    let item: Value = serde_json::from_str(&b.here.vault.read(&Item::Saved, "b@x").unwrap().unwrap()).unwrap();
    assert_eq!(item["schema"], "airband.kept.claude-code.saved-login/1");
    let newer = json!({ "schema": "airband.kept.claude-code.saved-login/2", "email": "a@x" }).to_string();
    b.here.vault.write(&Item::Saved, "a@x", &newer).unwrap();
    assert!(saved::saved(&b.here, "a@x").is_err());
    assert!(saved::keep(&b.here, "a@x", &login("a2", "r-a2", true), &json!({})).is_err());
    assert_eq!(b.here.vault.read(&Item::Saved, "a@x").unwrap().unwrap(), newer);
    let newer = r#"{"schema":"airband.kept.claude-code.accounts/2","accounts":{"moved":true}}"#;
    std::fs::write(&list, newer).unwrap();
    assert!(saved::index(&b.here).is_err());
    assert!(saved::keep(&b.here, "c@x", &login("c", "r-c", true), &json!({})).is_err());
    assert!(saved::forget(&b.here, "b@x").is_err());
    assert_eq!(std::fs::read_to_string(&list).unwrap(), newer);
}

#[test]
fn cleared_tokens_without_ended_flag_count_as_signed_out_and_switch_restores_saved_login() {
    let b = bench(ProbeLog::default());
    // Saved vault has fresh tokens for a@x, while live .credentials.json has empty tokens and no `loginEnded` flag.
    put_saved(&b, "a@x", login("a-fresh", "r-fresh", true));
    put_live(&b, "a@x", json!({ "accessToken": "", "refreshToken": "", "expiresAt": 0 }));

    assert_eq!(live::who(&b.here, &["a@x".into()]).unwrap(), live::Live::Out);
    let (accounts, _) = list_reporting(&b.here, false, &|_| {});
    assert_eq!(accounts.len(), 1);
    assert!(!accounts[0].live, "cleared live tokens must not show as active/in use");

    // Switching to a@x restores the fresh saved login instead of treating it as a no-op or saving empty tokens.
    let handle = switch_in(&b.here, "a@x").unwrap();
    drop(handle);
    let live_blob: Value = serde_json::from_str(&b.here.vault.read(&live_item(), "me").unwrap().unwrap()).unwrap();
    assert_eq!(live_blob["claudeAiOauth"]["accessToken"], "a-fresh");
    assert_eq!(live_blob["claudeAiOauth"]["refreshToken"], "r-fresh");
    assert_eq!(saved::refresh_token_of(&b.here, "a@x").as_deref(), Some("r-fresh"));
}

#[test]
fn apply_live_updates_signed_out_or_same_account_but_leaves_other_live_account_alone() {
    let b = bench(ProbeLog::default());
    let acct_a = json!({ "accountUuid": "u-a", "emailAddress": "a@x", "organizationUuid": "o-1" });
    let acct_b = json!({ "accountUuid": "u-b", "emailAddress": "b@x", "organizationUuid": "o-1" });

    // 1. Live signed out (cleared tokens): re-adding a@x refreshes live credentials immediately.
    put_live(&b, "a@x", json!({ "accessToken": "", "refreshToken": "", "expiresAt": 0 }));
    let fresh_a = login("a-new", "r-a-new", true);
    put_saved(&b, "a@x", fresh_a.clone());
    apply_live_if_inactive_or_same(&b.here, "a@x", &fresh_a, &acct_a);
    let live_blob: Value = serde_json::from_str(&b.here.vault.read(&live_item(), "me").unwrap().unwrap()).unwrap();
    assert_eq!(live_blob["claudeAiOauth"]["accessToken"], "a-new");

    // 2. Live on a@x, adding a different account b@x: live a@x stays untouched.
    let fresh_b = login("b-new", "r-b-new", true);
    put_saved(&b, "b@x", fresh_b.clone());
    apply_live_if_inactive_or_same(&b.here, "b@x", &fresh_b, &acct_b);
    let live_blob: Value = serde_json::from_str(&b.here.vault.read(&live_item(), "me").unwrap().unwrap()).unwrap();
    assert_eq!(live_blob["claudeAiOauth"]["accessToken"], "a-new");

    // 3. Live on a@x, re-adding a@x with newer tokens: live a@x updates to the newer tokens.
    let newer_a = login("a-newer", "r-a-newer", true);
    put_saved(&b, "a@x", newer_a.clone());
    apply_live_if_inactive_or_same(&b.here, "a@x", &newer_a, &acct_a);
    let live_blob: Value = serde_json::from_str(&b.here.vault.read(&live_item(), "me").unwrap().unwrap()).unwrap();
    assert_eq!(live_blob["claudeAiOauth"]["accessToken"], "a-newer");
}

#[test]
fn saved_account_with_cleared_tokens_reports_sign_in_again_and_refuses_switch() {
    let b = bench(ProbeLog::default());
    put_live(&b, "a@x", login("a-access", "r-a", true));
    put_saved(&b, "a@x", login("a-access", "r-a", true));
    put_saved(&b, "b@x", json!({ "accessToken": "", "refreshToken": "", "expiresAt": 0 }));
    // Even if a fresh cached snapshot exists for b@x, cleared tokens must report SignInAgain.
    let who_b = identity(&b.here, "b@x", false);
    let now = airband_core::clock::now_ms();
    usage_cache::record_snapshot_in(&b.here.usage_dir, TOOL, &who_b, "b@x", vec![Limit { name: "week".into(), used: 0.0, resets_at: Some(now + 600_000) }], now - 1_000, "test-box");

    let (accounts, _) = list_reporting(&b.here, false, &|_| {});
    let row_b = accounts.iter().find(|a| a.id == "b@x").unwrap();
    assert!(!row_b.live);
    assert!(row_b.limits.is_empty());
    assert!(row_b.problem.as_deref().is_some_and(|p| p.contains("Sign in again")), "{:?}", row_b.problem);

    let err = switch_in(&b.here, "b@x").unwrap_err();
    assert!(err.said().contains("Sign in again"), "{}", err.said());
    // Live account a@x stays untouched.
    let live_blob: Value = serde_json::from_str(&b.here.vault.read(&live_item(), "me").unwrap().unwrap()).unwrap();
    assert_eq!(live_blob["claudeAiOauth"]["accessToken"], "a-access");
}
