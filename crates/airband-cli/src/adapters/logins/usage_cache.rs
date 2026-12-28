//! Disk cache for observed per-account rate limits (`~/.airband/usage.json`).
//!
//! Holds only `(harness, identity/label, limits, observed_at, by)` — never tokens or secrets.
//! Both the tower and held agent holders (`hold/holder.rs`) write here under `usage.lock` so passive
//! `rate_limit_event` frames and peer-synced observations immediately show up on the Accounts screen.
use airband_core::identity::AccountIdentity;
use airband_core::radio::{Account, Limit};
use airband_core::usage::{UsageBook, account_key};
use std::path::{Path, PathBuf};

fn path_in(dir: &Path) -> PathBuf {
    dir.join("usage.json")
}

fn lock_in(dir: &Path) -> PathBuf {
    dir.join("usage.lock")
}

/// Current computer's station name for tagging observations, without touching the vault during tests.
pub(crate) fn local_station() -> String {
    #[cfg(test)]
    {
        "test".into()
    }
    #[cfg(not(test))]
    {
        crate::config::load().map(|c| crate::config::station(&c)).unwrap_or_default()
    }
}

/// Read the usage book from `dir`. Missing or unreadable files yield an empty book.
pub(crate) fn read_in(dir: &Path) -> UsageBook {
    airband_io::files::read_bytes(&path_in(dir))
        .ok()
        .flatten()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Read the usage book from airband's folder (`~/.airband/usage.json`).
pub(crate) fn read() -> UsageBook {
    read_in(&crate::config::dir())
}

/// Last modification time of `usage.json`, used to detect passive writes from holder processes.
pub(crate) fn modified_ms_in(dir: &Path) -> u64 {
    airband_io::files::metadata(&path_in(dir))
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

pub(crate) fn modified_ms() -> u64 {
    modified_ms_in(&crate::config::dir())
}

fn update_in(dir: &Path, f: impl FnOnce(&mut UsageBook) -> bool) -> (UsageBook, bool) {
    let Ok(_held) = crate::lock::take(&lock_in(dir)) else {
        return (read_in(dir), false);
    };
    let mut book = read_in(dir);
    let changed = f(&mut book);
    if changed && let Ok(bytes) = serde_json::to_vec(&book) {
        airband_io::files::make_folder(dir).ok();
        airband_io::files::write_private(&path_in(dir), bytes).ok();
    }
    (book, changed)
}

/// Record a full usage snapshot for one account in `dir`. Returns true when the book changed.
pub(crate) fn record_snapshot_in(
    dir: &Path,
    harness: &str,
    identity: &AccountIdentity,
    label: &str,
    limits: Vec<Limit>,
    at: u64,
    by: &str,
) -> bool {
    let Some(key) = account_key(harness, identity, label) else { return false };
    update_in(dir, |book| book.record(key, limits, at, by)).1
}

/// Record a full usage snapshot for one account in `~/.airband/usage.json`.
pub(crate) fn record_snapshot(
    harness: &str,
    identity: &AccountIdentity,
    label: &str,
    limits: Vec<Limit>,
    by: &str,
) -> bool {
    record_snapshot_in(&crate::config::dir(), harness, identity, label, limits, airband_core::clock::now_ms(), by)
}

/// Merge passively observed window updates (such as a Claude `rate_limit_event`) into `dir`.
pub(crate) fn record_windows_in(
    dir: &Path,
    harness: &str,
    identity: &AccountIdentity,
    label: &str,
    limits: Vec<Limit>,
    at: u64,
    by: &str,
) -> bool {
    let Some(key) = account_key(harness, identity, label) else { return false };
    update_in(dir, |book| book.merge_windows(key, limits, at, by)).1
}

/// Merge passively observed window updates into `~/.airband/usage.json`.
pub(crate) fn record_windows(
    harness: &str,
    identity: &AccountIdentity,
    label: &str,
    limits: Vec<Limit>,
    by: &str,
) -> bool {
    record_windows_in(&crate::config::dir(), harness, identity, label, limits, airband_core::clock::now_ms(), by)
}

/// Merge a peer computer's usage book into `dir`, returning `(merged_book, changed)`.
pub(crate) fn take_peer_in(dir: &Path, told: UsageBook) -> (UsageBook, bool) {
    update_in(dir, |book| book.take(told))
}

/// Overlay cached/synced limits onto accounts that do not already have freshly read limits.
pub(crate) fn apply(book: &UsageBook, accounts: &mut [Account], now_ms: u64) {
    for a in accounts {
        if !a.limits.is_empty() {
            continue;
        }
        if let Some(key) = account_key(&a.harness, &a.identity, &a.label)
            && let Some(entry) = book.get(&key)
        {
            a.limits = entry.effective_limits(now_ms);
        }
    }
}

/// Record every account that carries limits into `dir`. Returns true when anything changed.
pub(crate) fn record_accounts_in(dir: &Path, accounts: &[Account], at: u64, by: &str) -> bool {
    let updates: Vec<(String, Vec<Limit>)> = accounts
        .iter()
        .filter(|a| !a.limits.is_empty())
        .filter_map(|a| Some((account_key(&a.harness, &a.identity, &a.label)?, a.limits.clone())))
        .collect();
    if updates.is_empty() {
        return false;
    }
    update_in(dir, |book| {
        let mut changed = false;
        for (key, limits) in updates {
            changed |= book.record(key, limits, at, by);
        }
        changed
    })
    .1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_cache_round_trips_and_overlays_accounts() {
        let dir = std::env::temp_dir().join(format!("airband-usage-cache-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let id = AccountIdentity::Id { id: "u-1".into(), org: Some("o-1".into()) };
        assert!(record_snapshot_in(&dir, "claude-code", &id, "a@x", vec![Limit { name: "week".into(), used: 0.42, resets_at: Some(9_000) }], 1_000, "pc"));
        let book = read_in(&dir);
        let mut accounts = vec![Account { id: "a@x".into(), harness: "claude-code".into(), label: "a@x".into(), identity: id.clone(), ..Default::default() }];
        apply(&book, &mut accounts, 2_000);
        assert_eq!(accounts[0].limits.len(), 1);
        assert!((accounts[0].limits[0].used - 0.42).abs() < 1e-9);
        // Past reset time: immediately reflects reset (0%).
        accounts[0].limits.clear();
        apply(&book, &mut accounts, 9_500);
        assert_eq!(accounts[0].limits[0].used, 0.0);
        assert_eq!(accounts[0].limits[0].resets_at, None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
