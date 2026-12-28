//! Per-account rate-limit observations kept on disk and passed between linked computers (`/v1/peer/usage`).
//!
//! Each account is keyed by its harness and canonical identity (or email label when a tool has no local
//! account id), never by any token or secret. Of two observations for the same account, the newer
//! `(observed_at, by)` wins wherever they meet, so every linked computer converges on the freshest rate limits
//! without each machine having to poll providers independently.
use crate::identity::AccountIdentity;
use crate::radio::Limit;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How many account entries are kept in a synced book.
pub const KEEP_MOST: usize = 128;
/// Maximum windows kept per account.
pub const LIMITS_MOST: usize = 16;
/// Maximum length of an account key, window name, or station name.
pub const LONGEST: usize = 240;

/// One account's last observed rate-limit windows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ObservedUsage {
    #[serde(default)]
    pub limits: Vec<Limit>,
    /// When these limits were observed, in milliseconds since 1970.
    #[serde(default)]
    pub observed_at: u64,
    /// Station that observed them (deterministic tie-breaker when timestamps match).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
}

impl ObservedUsage {
    /// Whether this observation is newer than `other` by timestamp, then station id.
    pub fn newer_than(&self, other: &ObservedUsage) -> bool {
        (self.observed_at, self.by.as_str()) > (other.observed_at, other.by.as_str())
    }

    /// Whether any window had a reset deadline that has now passed since it was observed.
    pub fn needs_reset_refresh(&self, now_ms: u64) -> bool {
        self.limits.iter().any(|l| l.resets_at.is_some_and(|r| r <= now_ms && self.observed_at < r))
    }

    /// Whether this observation is still fresh enough to serve without re-probing.
    pub fn is_fresh(&self, now_ms: u64, max_age_ms: u64) -> bool {
        !self.limits.is_empty() && now_ms.saturating_sub(self.observed_at) < max_age_ms && !self.needs_reset_refresh(now_ms)
    }

    /// Limits as they apply at `now_ms`: any window whose reset time has already passed is shown as reset (0%)
    /// while a fresh post-expiration check runs.
    pub fn effective_limits(&self, now_ms: u64) -> Vec<Limit> {
        self.limits
            .iter()
            .map(|l| {
                if l.resets_at.is_some_and(|r| r <= now_ms) {
                    Limit { name: l.name.clone(), used: 0.0, resets_at: None }
                } else {
                    l.clone()
                }
            })
            .collect()
    }
}

/// Canonical cross-machine key for an account: its harness plus its stable identity, or its non-anonymous label
/// (email) when the tool records no local account id.
pub fn account_key(harness: &str, identity: &AccountIdentity, label: &str) -> Option<String> {
    if harness.is_empty() || harness.len() > 64 {
        return None;
    }
    let key = match identity {
        AccountIdentity::Id { id, org } if !id.is_empty() => match org {
            Some(org) if !org.is_empty() => format!("{harness}:id:{id}:{org}"),
            _ => format!("{harness}:id:{id}"),
        },
        AccountIdentity::Key { fingerprint, .. } if !fingerprint.is_empty() => {
            format!("{harness}:key:{fingerprint}")
        }
        _ => {
            let trimmed = label.trim();
            if trimmed.is_empty() || trimmed.starts_with("login ") {
                return None;
            }
            format!("{harness}:label:{}", trimmed.to_ascii_lowercase())
        }
    };
    (key.len() <= LONGEST).then_some(key)
}

/// All observed account rate limits on a computer, synced whole between linked peers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageBook {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub accounts: BTreeMap<String, ObservedUsage>,
}

fn clean_limits(limits: Vec<Limit>) -> Vec<Limit> {
    limits
        .into_iter()
        .filter(|l| !l.name.is_empty() && l.name.len() <= LONGEST && l.used.is_finite())
        .take(LIMITS_MOST)
        .map(|l| Limit { name: l.name, used: l.used.clamp(0.0, 1.0), resets_at: l.resets_at.filter(|&r| r > 0) })
        .collect()
}

/// Keep longer windows first when merging partial window updates (matching `Account::limits`).
fn window_rank(name: &str) -> u8 {
    let lower = name.to_ascii_lowercase();
    if lower.contains("month") {
        0
    } else if lower.contains("week") {
        1
    } else if lower.contains("day") {
        2
    } else if lower.contains("hour") {
        3
    } else {
        4
    }
}

impl UsageBook {
    pub fn is_empty(&self) -> bool {
        self.accounts.is_empty()
    }

    pub fn get(&self, key: &str) -> Option<&ObservedUsage> {
        self.accounts.get(key)
    }

    /// Record a complete snapshot of limits for `key`. Returns true if the book changed.
    pub fn record(&mut self, key: String, limits: Vec<Limit>, at: u64, by: &str) -> bool {
        let limits = clean_limits(limits);
        if key.is_empty() || key.len() > LONGEST || limits.is_empty() {
            return false;
        }
        let next = ObservedUsage { limits, observed_at: at, by: by.chars().take(LONGEST).collect() };
        match self.accounts.get(&key) {
            Some(prev) if !next.newer_than(prev) && prev.observed_at > next.observed_at => false,
            // Avoid churning disk/peer sync when identical limits are re-read passively within 60 seconds.
            Some(prev) if prev.limits == next.limits && next.observed_at.saturating_sub(prev.observed_at) < 60_000 => false,
            None if self.accounts.len() >= KEEP_MOST => false,
            _ => {
                self.accounts.insert(key, next);
                true
            }
        }
    }

    /// Merge one or more passively observed windows (such as a single `rate_limit_event` frame) into `key`,
    /// preserving other non-expired windows already recorded for that account.
    pub fn merge_windows(&mut self, key: String, updates: Vec<Limit>, at: u64, by: &str) -> bool {
        let updates = clean_limits(updates);
        if key.is_empty() || key.len() > LONGEST || updates.is_empty() {
            return false;
        }
        let mut merged = self
            .accounts
            .get(&key)
            .map(|prev| {
                prev.limits
                    .iter()
                    .filter(|l| l.resets_at.is_none_or(|r| r > at))
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for u in updates {
            if let Some(slot) = merged.iter_mut().find(|l| l.name == u.name) {
                *slot = u;
            } else {
                merged.push(u);
            }
        }
        merged.sort_by(|a, b| window_rank(&a.name).cmp(&window_rank(&b.name)).then_with(|| a.name.cmp(&b.name)));
        merged.truncate(LIMITS_MOST);
        self.record(key, merged, at, by)
    }

    /// Take every newer observation from `told`. Returns true if anything changed.
    pub fn take(&mut self, told: UsageBook) -> bool {
        let mut changed = false;
        for (key, mut entry) in told.accounts {
            if key.is_empty() || key.len() > LONGEST || entry.by.len() > LONGEST {
                continue;
            }
            entry.limits = clean_limits(entry.limits);
            if entry.limits.is_empty() {
                continue;
            }
            let room = self.accounts.len() < KEEP_MOST;
            match self.accounts.get_mut(&key) {
                Some(kept) if !entry.newer_than(kept) => {}
                Some(kept) => {
                    *kept = entry;
                    changed = true;
                }
                None if room => {
                    self.accounts.insert(key, entry);
                    changed = true;
                }
                None => {}
            }
        }
        changed
    }
}

/// The route linked computers use to exchange observed account rate limits (opened only by a pair's key).
pub mod peer_at {
    use crate::wire::Nothing;
    crate::wire::endpoints! {
        /// Observed account rate limits, answered with this computer's; each side keeps the newest per account.
        Usage: Post "/v1/peer/usage", Nothing, super::UsageBook => super::UsageBook;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lim(name: &str, used: f64, resets_at: Option<u64>) -> Limit {
        Limit { name: name.into(), used, resets_at }
    }

    #[test]
    fn account_key_prefers_stable_identity_and_skips_anonymous_labels() {
        let id = AccountIdentity::Id { id: "acc-1".into(), org: Some("org-1".into()) };
        assert_eq!(account_key("claude-code", &id, "me@example.com").as_deref(), Some("claude-code:id:acc-1:org-1"));
        assert_eq!(account_key("antigravity-cli", &AccountIdentity::None, "Me@Example.com").as_deref(), Some("antigravity-cli:label:me@example.com"));
        assert_eq!(account_key("opencode", &AccountIdentity::None, "login 02e11987"), None);
    }

    #[test]
    fn newer_peer_observations_win_and_expired_windows_reset_and_request_refresh() {
        let mut a = UsageBook::default();
        let mut b = UsageBook::default();
        let key = "claude-code:id:acc-1".to_string();
        assert!(a.record(key.clone(), vec![lim("week", 0.40, Some(1_000))], 500, "mac"));
        assert!(b.record(key.clone(), vec![lim("week", 1.0, Some(1_000))], 800, "pc"));
        assert!(a.take(b.clone()));
        assert_eq!(a.get(&key).unwrap().limits[0].used, 1.0);
        // Older observation arriving late changes nothing.
        let mut stale = UsageBook::default();
        stale.record(key.clone(), vec![lim("week", 0.20, Some(1_000))], 600, "mini");
        assert!(!a.take(stale));
        assert_eq!(a.get(&key).unwrap().limits[0].used, 1.0);

        // Before reset: not needing reset refresh, keeps 1.0.
        let entry = a.get(&key).unwrap();
        assert!(!entry.needs_reset_refresh(999));
        assert_eq!(entry.effective_limits(999)[0].used, 1.0);
        // At/after reset: flagged for post-expiration refresh and shown as 0% immediately.
        assert!(entry.needs_reset_refresh(1_000));
        assert_eq!(entry.effective_limits(1_000)[0].used, 0.0);
        assert_eq!(entry.effective_limits(1_000)[0].resets_at, None);
    }

    #[test]
    fn merge_windows_combines_separate_rate_limit_events_in_order() {
        let mut book = UsageBook::default();
        let key = "claude-code:id:acc-1".to_string();
        assert!(book.merge_windows(key.clone(), vec![lim("5 hours", 0.25, Some(5_000))], 1_000, "pc"));
        assert!(book.merge_windows(key.clone(), vec![lim("week", 0.10, Some(9_000))], 1_100, "pc"));
        let names: Vec<_> = book.get(&key).unwrap().limits.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["week", "5 hours"]);
    }
}
