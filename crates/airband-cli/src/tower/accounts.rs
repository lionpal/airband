//! Accounts: the logins the harnesses on this computer can run under, how much of each is used, and switching.
//! The tower caches observed rate limits on disk (`~/.airband/usage.json`), merges peer-synced observations from
//! linked computers (`/v1/peer/usage`), and runs periodic keepalive + post-expiration reset checks in the
//! background via each tool's official CLI — never calling provider OAuth APIs directly.
use super::*;
use airband_core::radio::{Accounts, UseAccount};
use airband_core::usage::UsageBook;

/// How long an in-memory answer is good for, and how soon a radio that asks for a fresh one can have another.
const GOOD_FOR: Duration = Duration::from_secs(300);
const FRESH_AFTER: Duration = Duration::from_secs(20);
/// Check every 5 minutes for passive holder updates, expired rate-limit windows needing a reset refresh, and
/// periodic 3-hour inactive-account keepalive (a fast no-op when nothing is due).
pub(super) const LOOK_EVERY: Duration = Duration::from_secs(5 * 60);
/// How long an account that just hit a usage limit is avoided by auto-switching when no reset timestamp was reported.
const DEFAULT_EXHAUST_COOLDOWN: Duration = Duration::from_secs(10 * 60);
/// Bounds on an exhaustion cooldown derived from a reported `Resets::At` timestamp.
const MIN_EXHAUST_COOLDOWN: Duration = Duration::from_secs(60);
const MAX_EXHAUST_COOLDOWN: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// Dedup window for older holders or terminal agents that do not report a startup login fingerprint: a second
/// limit hit for the same provider within this window after an auto-switch is treated as part of the same storm.
const UNTAGGED_SWITCH_COOLDOWN: Duration = Duration::from_secs(60);
/// Max concurrent held-agent restarts per provider after an auto-switch, so a 200-agent storm drains smoothly.
const AUTO_RESUME_CONCURRENCY: usize = 4;

#[derive(Default)]
pub(super) struct Kept {
    switching: Arc<tokio::sync::Mutex<()>>,
    usage: std::sync::Mutex<Arc<Usage>>,
    known: std::sync::Mutex<Vec<String>>,
    /// Synced + locally observed rate limits across all tools and linked peers.
    book: std::sync::Mutex<UsageBook>,
    /// True in the real tower (persists to `~/.airband/usage.json`); false in isolated unit tests.
    use_disk: bool,
    /// Last observed mtime of `~/.airband/usage.json`, to spot passive writes from held sessions.
    disk_mtime: std::sync::Mutex<u64>,
    /// Per-provider auto-switch deduplication gates, exhaustion windows, and resume concurrency limiters.
    auto: std::sync::Mutex<std::collections::HashMap<String, Arc<HarnessAuto>>>,
}

struct HarnessAuto {
    /// Serializes auto-switch evaluation and switching for one provider on this computer.
    gate: tokio::sync::Mutex<()>,
    /// Caps concurrent holder revivals for this provider after an auto-switch.
    resume_slots: Arc<tokio::sync::Semaphore>,
    /// Exhausted accounts and last auto-switch metadata for this provider.
    state: std::sync::Mutex<AutoState>,
}

#[derive(Default)]
struct AutoState {
    /// Account keys (`id:<id>` or `fp:<fingerprint>`) known to be at their usage limit until `Instant`.
    exhausted: std::collections::HashMap<String, Instant>,
    /// Most recent auto-switch performed for this provider on this computer.
    last_switch: Option<LastSwitch>,
}

#[derive(Clone)]
struct LastSwitch {
    at: Instant,
}

/// Outcome of checking whether to auto-switch accounts after a provider usage limit hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AutoSwitch {
    /// Experimental auto-switch is off; caller may still handle a manual switch.
    Off,
    /// This call switched the provider to a non-exhausted alternative account.
    Switched,
    /// Another concurrent agent for the same provider already switched away from the exhausted account.
    AlreadySwitched,
    /// Auto-switch is on, but no non-exhausted alternative saved account is available.
    NoneAvailable,
}

#[derive(Default)]
struct Usage(Arc<tokio::sync::Mutex<Option<(Instant, Accounts)>>>, Coming);

impl Kept {
    pub(super) fn on_disk() -> Self {
        let book = crate::adapters::logins::usage_cache::read();
        let mtime = crate::adapters::logins::usage_cache::modified_ms();
        Self { book: std::sync::Mutex::new(book), use_disk: true, disk_mtime: std::sync::Mutex::new(mtime), ..Self::default() }
    }

    fn current(&self) -> Arc<Usage> {
        crate::lock::held(&self.usage).clone()
    }

    fn switched(&self) {
        *crate::lock::held(&self.usage) = Arc::default();
    }

    fn harness_auto(&self, harness: &str) -> Arc<HarnessAuto> {
        let mut map = crate::lock::held(&self.auto);
        map.entry(harness.to_string())
            .or_insert_with(|| {
                Arc::new(HarnessAuto {
                    gate: tokio::sync::Mutex::new(()),
                    resume_slots: Arc::new(tokio::sync::Semaphore::new(AUTO_RESUME_CONCURRENCY)),
                    state: std::sync::Mutex::new(AutoState::default()),
                })
            })
            .clone()
    }

    fn note_manual_switch(&self, harness: &str, id: &str) {
        let entry = self.harness_auto(harness);
        let mut state = crate::lock::held(&entry.state);
        state.last_switch = None;
        state.exhausted.remove(&format!("id:{id}"));
    }
}

/// Concurrency limiter for resuming interrupted held agents of `harness` after a usage limit switch.
pub(super) fn resume_slots(app: &App, harness: &str) -> Arc<tokio::sync::Semaphore> {
    app.accounts.harness_auto(harness).resume_slots.clone()
}

/// The accounts that have answered so far, grouped by tool.
type Coming = Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<airband_core::radio::Account>>>>;

/// Reload any newer passive observations written to `~/.airband/usage.json` by held session holders.
fn sync_from_disk(app: &Arc<App>) -> bool {
    if !app.accounts.use_disk {
        return false;
    }
    let mtime = crate::adapters::logins::usage_cache::modified_ms();
    let mut last = crate::lock::held(&app.accounts.disk_mtime);
    if mtime == 0 || mtime == *last {
        return false;
    }
    *last = mtime;
    drop(last);
    let on_disk = crate::adapters::logins::usage_cache::read();
    crate::lock::held(&app.accounts.book).take(on_disk)
}

/// Current usage book (including any passive writes from held sessions).
pub(super) fn usage_book(app: &Arc<App>) -> UsageBook {
    let _ = sync_from_disk(app);
    crate::lock::held(&app.accounts.book).clone()
}

/// Merge a peer computer's usage observations into ours (and onto disk in production). Returns our merged book.
pub(super) fn take_peer_usage(app: &Arc<App>, told: UsageBook) -> UsageBook {
    if app.accounts.use_disk {
        let (merged, changed) = crate::adapters::logins::usage_cache::take_peer_in(&crate::config::dir(), told);
        *crate::lock::held(&app.accounts.book) = merged.clone();
        *crate::lock::held(&app.accounts.disk_mtime) = crate::adapters::logins::usage_cache::modified_ms();
        if changed {
            app.accounts.switched();
        }
        return merged;
    }
    let mut book = crate::lock::held(&app.accounts.book);
    book.take(told);
    book.clone()
}

fn overlay_usage(app: &Arc<App>, value: &mut Accounts) {
    let book = usage_book(app);
    crate::adapters::logins::usage_cache::apply(&book, &mut value.accounts, airband_core::clock::now_ms());
}

/// Keep saved logins alive, refresh expired rate-limit windows back to 0%, and sync passive observations to peers.
pub(super) async fn maintain(app: Arc<App>) {
    let passive_changed = sync_from_disk(&app);
    let book_snapshot = usage_book(&app);
    let app2 = app.clone();
    let probed_changed = tokio::task::spawn_blocking(move || {
        let local = crate::adapters::read_accounts(true);
        *crate::lock::held(&app2.accounts.known) = local.accounts.into_iter().map(|a| a.harness).collect();
        crate::adapters::logins::keep_saved(&book_snapshot)
    })
    .await
    .unwrap_or(false);
    let reloaded = sync_from_disk(&app);
    if passive_changed || probed_changed || reloaded {
        if probed_changed || reloaded {
            app.accounts.switched();
        }
        peers::usage::share_later(&app);
    }
}

/// Check whether passive local sources (held session `usage.json` writes or tool passive readers)
/// recorded newer rate limits since our last sync.
pub(super) async fn sync_passive(app: &Arc<App>) -> bool {
    let mut changed = sync_from_disk(app);
    if app.accounts.use_disk {
        let passive_changed = tokio::task::spawn_blocking(crate::adapters::logins::refresh_passive)
            .await
            .unwrap_or(false);
        if passive_changed {
            let _ = sync_from_disk(app);
            changed = true;
        }
    }
    if changed {
        app.accounts.switched();
    }
    changed
}

/// Record each account as it answers, even while others of the same tool are outstanding.
async fn read_all(app: Arc<App>, force_fresh: bool, coming: Coming, first: Arc<tokio::sync::Notify>) -> Result<Accounts, Accounts> {
    coming.lock().unwrap().clear();
    let app_done = app.clone();
    let result = tokio::task::spawn_blocking(move || {
        crate::adapters::read_accounts_each(false, force_fresh, &|account| {
            coming.lock().unwrap().entry(account.harness.clone()).or_default().push(account.clone());
            if !account.limits.is_empty() || account.problem.is_some() {
                first.notify_one();
            }
        })
    })
    .await
    .map_err(|_| Accounts { schema: airband_core::schema::Schema::newest(), note: Some("The accounts could not be read just now. Try again in a moment.".into()), ..Accounts::default() });
    if let Ok(ref accounts) = result {
        let station = config::station(&app_done.cfg());
        let now = airband_core::clock::now_ms();
        let changed = if app_done.accounts.use_disk {
            let c = crate::adapters::logins::usage_cache::record_accounts_in(&crate::config::dir(), &accounts.accounts, now, &station);
            let _ = sync_from_disk(&app_done);
            c
        } else {
            let mut book = crate::lock::held(&app_done.accounts.book);
            let mut c = false;
            for a in &accounts.accounts {
                if !a.limits.is_empty()
                    && let Some(key) = airband_core::usage::account_key(&a.harness, &a.identity, &a.label)
                {
                    c |= book.record(key, a.limits.clone(), now, &station);
                }
            }
            c
        };
        if changed {
            peers::usage::share_later(&app_done);
        }
    }
    result
}

/// Only copy matching usage onto local names. A zero checked_at means the list is incomplete.
fn with_coming(mut value: Accounts, coming: &Coming) -> Accounts {
    let coming = coming.lock().unwrap();
    for a in &mut value.accounts {
        if let Some(read) = coming.get(&a.harness).and_then(|of| of.iter().find(|r| r.id == a.id)) {
            if !read.limits.is_empty() {
                a.limits = read.limits.clone();
            }
            if read.problem.is_some() {
                a.problem = read.problem.clone();
            }
        }
    }
    value
}

async fn read(names_only: bool) -> Result<Accounts, Accounts> {
    tokio::task::spawn_blocking(move || crate::adapters::read_accounts(names_only))
        .await
        .map_err(|_| Accounts { schema: airband_core::schema::Schema::newest(), note: Some("The accounts could not be read just now. Try again in a moment.".into()), ..Accounts::default() })
}

/// Settings can show the list (with cached/synced usage immediately!) while a fresh check runs in the background.
pub(super) async fn names(app: &Arc<App>) -> Accounts {
    let usage = app.accounts.current();
    if let Ok(kept) = usage.0.try_lock()
        && let Some((_, value)) = kept.as_ref().filter(|(at, _)| at.elapsed() < GOOD_FOR)
    {
        let mut out = value.clone();
        overlay_usage(app, &mut out);
        return out;
    }
    let mut out = with_coming(read(true).await.unwrap_or_else(|told| told), &usage.1);
    overlay_usage(app, &mut out);
    out
}

/// The accounts, from memory/disk cache when recent enough. Held while refreshing so concurrent asks share one check.
pub(super) async fn list(app: &Arc<App>, fresh: bool) -> Accounts {
    let usage = app.accounts.current();
    if let Some(mut value) = check_usage(app, &usage, fresh).await
        && Arc::ptr_eq(&usage, &app.accounts.current())
    {
        overlay_usage(app, &mut value);
        return value;
    }
    let mut value = names(app).await;
    if value.checked_at == 0 && value.accounts.iter().any(|a| a.limits.is_empty()) {
        let note = "Checking remaining usage.";
        value.note = Some(match value.note { Some(previous) => format!("{previous} {note}"), None => note.into() });
    }
    value
}

async fn check_usage(app: &Arc<App>, usage: &Usage, fresh: bool) -> Option<Accounts> {
    let coming = usage.1.clone();
    let first = Arc::new(tokio::sync::Notify::new());
    let signal = first.clone();
    let app2 = app.clone();
    tokio::select! {
        result = bounded_list(usage, fresh, Duration::from_secs(5), move || read_all(app2, fresh, coming, signal)) => result,
        _ = async { first.notified().await; tokio::time::sleep(Duration::from_millis(150)).await } => None,
    }
}

async fn bounded_list<F, R>(cache: &Usage, fresh: bool, within: Duration, read: F) -> Option<Accounts>
where
    F: FnOnce() -> R + Send + 'static,
    R: std::future::Future<Output = Result<Accounts, Accounts>> + Send,
{
    let until = tokio::time::Instant::now() + within;
    let mut kept = tokio::time::timeout_at(until, cache.0.clone().lock_owned()).await.ok()?;
    if let Some((_, value)) = kept.as_ref().filter(|(at, _)| at.elapsed() < if fresh { FRESH_AFTER } else { GOOD_FOR }) {
        return Some(value.clone());
    }
    let reading = tokio::spawn(async move {
        match read().await {
            Ok(value) => {
                *kept = Some((Instant::now(), value.clone()));
                value
            }
            Err(told) => told,
        }
    });
    tokio::time::timeout_at(until, reading).await.ok()?.ok()
}

pub(super) async fn start_as(app: &Arc<App>, tool: Option<&str>, id: &str) -> Result<String, String> {
    let listed = names(app).await;
    let Some(account) = listed.accounts.into_iter().find(|a| a.id == id && tool.is_none_or(|t| a.harness == t)) else {
        return Err("That account isn't on this computer any more.".into());
    };
    if !account.live {
        switch(app, UseAccount { harness: account.harness.clone(), id: account.id }).await?;
    }
    Ok(account.harness)
}

pub(super) fn tools_signed_in(app: &App) -> Vec<String> {
    let usage = app.accounts.current();
    if let Ok(kept) = usage.0.try_lock()
        && let Some((_, value)) = kept.as_ref()
    {
        return value.accounts.iter().map(|a| a.harness.clone()).collect();
    }
    crate::lock::held(&app.accounts.known).clone()
}

pub(super) async fn switch(app: &Arc<App>, to: UseAccount) -> Result<Accounts, String> {
    let guard = app.accounts.switching.clone().try_lock_owned()
        .map_err(|_| "An account switch is already in progress. No second switch was started.".to_string())?;
    let harness = to.harness.clone();
    let id = to.id.clone();
    let local = switch_with_guard(app, guard, to).await?;
    app.accounts.note_manual_switch(&harness, &id);
    Ok(local)
}

async fn switch_with_guard(app: &Arc<App>, guard: tokio::sync::OwnedMutexGuard<()>, to: UseAccount) -> Result<Accounts, String> {
    let UseAccount { harness, id } = to;
    let tower = app.clone();
    let started = Instant::now();
    let mut local = tokio::task::spawn_blocking(move || {
        let _guard = guard;
        let _holding = crate::adapters::use_account(&harness, &id)?;
        tower.settings.standby.clear();
        tower.accounts.switched();
        log(format!("{harness} now runs as another of his accounts ({} ms)", started.elapsed().as_millis()));
        let now = crate::adapters::read_accounts(true);
        *crate::lock::held(&tower.accounts.known) = now.accounts.iter().map(|a| a.harness.clone()).collect();
        Ok::<_, String>(now)
    })
    .await
    .map_err(|_| "Check which account is in use. The switch could not be confirmed.".to_string())??;
    overlay_usage(app, &mut local);
    let note = "Switched.";
    local.note = Some(match local.note { Some(previous) => format!("{note} {previous}"), None => note.into() });
    Ok(local)
}

fn exhaust_until(now: Instant, resets: Option<&airband_core::failure::Resets>, now_ms: u64) -> Instant {
    let wait = match resets {
        Some(airband_core::failure::Resets::At(secs)) if secs.saturating_mul(1000) > now_ms => {
            let delta = Duration::from_millis(secs.saturating_mul(1000).saturating_sub(now_ms));
            delta.clamp(MIN_EXHAUST_COOLDOWN, MAX_EXHAUST_COOLDOWN)
        }
        _ => DEFAULT_EXHAUST_COOLDOWN,
    };
    now + wait
}

/// Choose the best non-exhausted alternative account for `harness`, ranking by lowest max recorded window usage
/// (unknown usage sits at 0.5 so known low-usage accounts win over unknown, and unknown wins over nearly-full).
fn pick_alternative<'a>(
    accounts: &'a [airband_core::radio::Account],
    harness: &str,
    exhausted: &std::collections::HashMap<String, Instant>,
    now: Instant,
) -> Option<&'a airband_core::radio::Account> {
    let is_exhausted = |a: &airband_core::radio::Account| -> bool {
        if exhausted.get(&format!("id:{}", a.id)).is_some_and(|&until| until > now) {
            return true;
        }
        if let Some(fp) = crate::adapters::login_fingerprint(harness, &a.identity)
            && exhausted.get(&format!("fp:{fp}")).is_some_and(|&until| until > now)
        {
            return true;
        }
        a.limits.iter().any(|l| l.used >= 0.995)
    };
    let score = |a: &airband_core::radio::Account| -> f64 {
        a.limits.iter().map(|l| l.used).fold(None, |acc: Option<f64>, u| Some(acc.map_or(u, |m| m.max(u)))).unwrap_or(0.5)
    };
    accounts
        .iter()
        .filter(|a| a.harness == harness && !a.live && !is_exhausted(a))
        .min_by(|a, b| score(a).total_cmp(&score(b)).then_with(|| a.id.cmp(&b.id)))
}

fn record_exhausted_usage(app: &Arc<App>, account: &airband_core::radio::Account, resets: Option<&airband_core::failure::Resets>) {
    let now_ms = airband_core::clock::now_ms();
    let resets_at = match resets {
        Some(airband_core::failure::Resets::At(secs)) if secs.saturating_mul(1000) > now_ms => Some(secs.saturating_mul(1000)),
        _ => None,
    };
    let limit = airband_core::radio::Limit { name: "limit".into(), used: 1.0, resets_at };
    let station = config::station(&app.cfg());
    let changed = if app.accounts.use_disk {
        let c = crate::adapters::logins::usage_cache::record_windows_in(
            &crate::config::dir(),
            &account.harness,
            &account.identity,
            &account.label,
            vec![limit],
            now_ms,
            &station,
        );
        let _ = sync_from_disk(app);
        c
    } else if let Some(key) = airband_core::usage::account_key(&account.harness, &account.identity, &account.label) {
        crate::lock::held(&app.accounts.book).merge_windows(key, vec![limit], now_ms, &station)
    } else {
        false
    };
    if changed {
        app.accounts.switched();
        peers::usage::share_later(app);
    }
}

/// Deduplicated per-provider auto-switch when an agent hits a usage limit on this computer.
///
/// Serializes decisions per harness so 200 concurrent agents hitting the same exhausted account trigger at most
/// one switch; subsequent agents from the same exhausted login immediately observe `AutoSwitch::AlreadySwitched`.
pub(super) async fn auto_switch_on_limit(
    app: &Arc<App>,
    harness: &str,
    agent_login: Option<&str>,
    resets: Option<&airband_core::failure::Resets>,
) -> AutoSwitch {
    if !app.cfg().auto_switch_accounts {
        return AutoSwitch::Off;
    }
    let harness_auto = app.accounts.harness_auto(harness);
    let app_list = app.clone();
    let app_switch = app.clone();
    let app_mark = app.clone();
    let harness_owned = harness.to_string();
    let resets_owned = resets.cloned();
    auto_switch_with(
        &harness_auto,
        harness,
        agent_login,
        resets,
        || crate::adapters::current_login(&harness_owned),
        || async move { names(&app_list).await.accounts },
        |exhausted| {
            record_exhausted_usage(&app_mark, exhausted, resets_owned.as_ref());
        },
        |target_id| async move {
            let guard = app_switch.accounts.switching.clone().lock_owned().await;
            switch_with_guard(&app_switch, guard, UseAccount { harness: harness.to_string(), id: target_id }).await.map(|_| ())
        },
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn auto_switch_with<FL, LA, LFut, FM, FS, SFut>(
    harness_auto: &HarnessAuto,
    harness: &str,
    agent_login: Option<&str>,
    resets: Option<&airband_core::failure::Resets>,
    mut read_login: FL,
    list_accounts: LA,
    mark_exhausted: FM,
    do_switch: FS,
) -> AutoSwitch
where
    FL: FnMut() -> Option<String>,
    LA: FnOnce() -> LFut,
    LFut: std::future::Future<Output = Vec<airband_core::radio::Account>>,
    FM: FnOnce(&airband_core::radio::Account),
    FS: FnOnce(String) -> SFut,
    SFut: std::future::Future<Output = Result<(), String>>,
{
    let _gate = harness_auto.gate.lock().await;
    let now = Instant::now();
    let now_ms = airband_core::clock::now_ms();
    let until = exhaust_until(now, resets, now_ms);
    let current = read_login();
    {
        let mut state = crate::lock::held(&harness_auto.state);
        state.exhausted.retain(|_, exp| *exp > now);
        // If this agent ran under a known login and the computer has already moved off it, no second switch.
        if let (Some(failed), Some(now_fp)) = (agent_login, current.as_deref())
            && failed != now_fp
        {
            state.exhausted.entry(format!("fp:{failed}")).and_modify(|e| *e = (*e).max(until)).or_insert(until);
            return AutoSwitch::AlreadySwitched;
        }
        // Older holders / terminal agents have no startup fingerprint; deduplicate within the cooldown window.
        if agent_login.is_none()
            && state.last_switch.as_ref().is_some_and(|s| s.at.elapsed() < UNTAGGED_SWITCH_COOLDOWN)
        {
            return AutoSwitch::AlreadySwitched;
        }
        if let Some(now_fp) = current.as_deref() {
            state.exhausted.insert(format!("fp:{now_fp}"), until);
        }
    }

    let accounts = list_accounts().await;
    let live = accounts.iter().find(|a| a.harness == harness && a.live);
    if let Some(live_account) = live {
        mark_exhausted(live_account);
    }

    let (already_reported_empty, chosen) = {
        let mut state = crate::lock::held(&harness_auto.state);
        let was_already_exhausted = live.is_some_and(|a| state.exhausted.get(&format!("id:{}", a.id)).is_some_and(|&exp| exp > now));
        if let Some(a) = live {
            state.exhausted.insert(format!("id:{}", a.id), until);
            if let Some(fp) = crate::adapters::login_fingerprint(harness, &a.identity) {
                state.exhausted.insert(format!("fp:{fp}"), until);
            }
        }
        let picked = pick_alternative(&accounts, harness, &state.exhausted, now).cloned();
        (was_already_exhausted, picked)
    };

    let Some(candidate) = chosen else {
        if !already_reported_empty {
            log(format!("{harness}: usage limit hit and no other non-exhausted saved account is available"));
        }
        return AutoSwitch::NoneAvailable;
    };

    match do_switch(candidate.id.clone()).await {
        Ok(()) => {
            crate::lock::held(&harness_auto.state).last_switch = Some(LastSwitch { at: Instant::now() });
            log(format!("{harness}: auto-switched account after usage limit"));
            AutoSwitch::Switched
        }
        Err(why) => {
            log(format!("{harness}: auto-switch after usage limit failed: {why}"));
            AutoSwitch::NoneAvailable
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_that_has_come_is_put_on_the_local_list_tool_by_tool() {
        use airband_core::radio::{Account, Limit};
        let account = |tool: &str, id: &str| Account { id: id.into(), harness: tool.into(), ..Default::default() };
        let coming = Coming::default();
        let read = Account { limits: vec![Limit::default()], ..account("one", "a") };
        coming.lock().unwrap().insert("one".into(), vec![read]);
        let got = with_coming(Accounts { accounts: vec![account("one", "a"), account("one", "b"), account("two", "a")], ..Default::default() }, &coming);
        assert_eq!(got.accounts.iter().map(|a| a.limits.len()).collect::<Vec<_>>(), [1, 0, 0]);
        assert_eq!(got.checked_at, 0);
    }

    #[tokio::test]
    async fn a_switch_leaves_a_slow_check_and_its_partial_answers_behind() {
        let accounts = Kept::default();
        let before = accounts.current();
        let old = before.0.lock().await;
        before.1.lock().unwrap().insert("tool".into(), vec![Default::default()]);
        let switching = accounts.switching.try_lock().unwrap();
        assert!(accounts.switching.try_lock().is_err());
        accounts.switched();
        drop(switching);
        let after = accounts.current();
        assert!(after.1.lock().unwrap().is_empty());
        assert!(after.0.try_lock().unwrap().is_none());
        drop(old);
        let _ = bounded_list(&before, false, Duration::from_secs(2), || async {
            Ok(Accounts { checked_at: 123, ..Default::default() })
        }).await.unwrap();
        assert!(accounts.current().0.try_lock().unwrap().is_none());
        let got = bounded_list(&after, false, Duration::from_secs(2), || async {
            Ok(Accounts { checked_at: 456, ..Default::default() })
        }).await.unwrap();
        assert_eq!(got.checked_at, 456);
    }

    #[tokio::test]
    async fn a_slow_usage_check_returns_control_and_still_fills_the_cache_once() {
        let cache = Usage::default();
        let (finish, waiting) = tokio::sync::oneshot::channel::<Accounts>();
        assert!(bounded_list(&cache, false, Duration::from_millis(25), || async {
            Ok(waiting.await.unwrap())
        }).await.is_none());
        assert!(bounded_list(&cache, true, Duration::from_millis(25), || async {
            panic!("a retry started a second provider check")
        }).await.is_none());
        finish.send(Accounts { checked_at: 123, ..Default::default() }).unwrap();
        let got = bounded_list(&cache, false, Duration::from_secs(2), || async {
            panic!("the completed check was not cached")
        }).await.unwrap();
        assert_eq!(got.checked_at, 123);
    }

    #[tokio::test]
    async fn auto_switch_off_never_switches_accounts_on_limit() {
        let app = crate::tower::http::tests::app("auto-switch-off");
        assert!(!app.cfg().auto_switch_accounts, "off by default");
        let outcome = auto_switch_on_limit(&app, "tool-a", Some("fp:a"), None).await;
        assert_eq!(outcome, AutoSwitch::Off);
    }

    #[tokio::test]
    async fn two_hundred_concurrent_agents_hitting_limit_trigger_exactly_one_switch_per_provider() {
        use airband_core::radio::{Account, Limit};
        use std::sync::atomic::{AtomicUsize, Ordering};

        let kept = Kept::default();
        let active_a = Arc::new(std::sync::Mutex::new("acc-1".to_string()));
        let switches_a = Arc::new(AtomicUsize::new(0));
        let active_b = Arc::new(std::sync::Mutex::new("other-1".to_string()));
        let switches_b = Arc::new(AtomicUsize::new(0));

        let make_accounts = |harness: &str, live_id: &str| {
            vec![
                Account { id: format!("{harness}-1"), harness: harness.into(), label: "one@example.com".into(), live: live_id == format!("{harness}-1"), limits: vec![Limit { name: "5h".into(), used: 0.99, resets_at: None }], ..Default::default() },
                Account { id: format!("{harness}-2"), harness: harness.into(), label: "two@example.com".into(), live: live_id == format!("{harness}-2"), limits: vec![Limit { name: "5h".into(), used: 0.15, resets_at: None }], ..Default::default() },
                Account { id: format!("{harness}-3"), harness: harness.into(), label: "three@example.com".into(), live: live_id == format!("{harness}-3"), limits: vec![Limit { name: "5h".into(), used: 0.70, resets_at: None }], ..Default::default() },
            ]
        };
        *active_a.lock().unwrap() = "tool-a-1".into();
        *active_b.lock().unwrap() = "tool-b-1".into();

        // Spawn 200 concurrent agents on tool-a and 50 on tool-b all hitting the usage limit at once.
        let mut tasks = Vec::new();
        for _ in 0..200 {
            let ha = kept.harness_auto("tool-a");
            let active = active_a.clone();
            let active_sw = active_a.clone();
            let count = switches_a.clone();
            tasks.push(tokio::spawn(async move {
                auto_switch_with(
                    &ha,
                    "tool-a",
                    Some("fp:tool-a-1"),
                    None,
                    || Some(format!("fp:{}", active.lock().unwrap())),
                    || {
                        let live = active.lock().unwrap().clone();
                        async move { make_accounts("tool-a", &live) }
                    },
                    |_| {},
                    |target| async move {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                        *active_sw.lock().unwrap() = target;
                        count.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    },
                )
                .await
            }));
        }
        for _ in 0..50 {
            let hb = kept.harness_auto("tool-b");
            let active = active_b.clone();
            let active_sw = active_b.clone();
            let count = switches_b.clone();
            tasks.push(tokio::spawn(async move {
                auto_switch_with(
                    &hb,
                    "tool-b",
                    Some("fp:tool-b-1"),
                    None,
                    || Some(format!("fp:{}", active.lock().unwrap())),
                    || {
                        let live = active.lock().unwrap().clone();
                        async move { make_accounts("tool-b", &live) }
                    },
                    |_| {},
                    |target| async move {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                        *active_sw.lock().unwrap() = target;
                        count.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    },
                )
                .await
            }));
        }

        let mut results_a = Vec::new();
        let mut results_b = Vec::new();
        for (i, t) in tasks.into_iter().enumerate() {
            let r = t.await.unwrap();
            if i < 200 { results_a.push(r); } else { results_b.push(r); }
        }

        // Exactly one switch per provider, picking the lowest-usage account (-2 at 15%, not -3 at 70%).
        assert_eq!(switches_a.load(Ordering::SeqCst), 1);
        assert_eq!(active_a.lock().unwrap().as_str(), "tool-a-2");
        assert_eq!(results_a.iter().filter(|&&r| r == AutoSwitch::Switched).count(), 1);
        assert_eq!(results_a.iter().filter(|&&r| r == AutoSwitch::AlreadySwitched).count(), 199);

        assert_eq!(switches_b.load(Ordering::SeqCst), 1);
        assert_eq!(active_b.lock().unwrap().as_str(), "tool-b-2");
        assert_eq!(results_b.iter().filter(|&&r| r == AutoSwitch::Switched).count(), 1);
        assert_eq!(results_b.iter().filter(|&&r| r == AutoSwitch::AlreadySwitched).count(), 49);

        // When tool-a-2 later hits its limit (agent started on fp:tool-a-2), it switches once more to tool-a-3
        // and never cycles back to exhausted tool-a-1.
        let ha = kept.harness_auto("tool-a");
        let r2 = auto_switch_with(
            &ha,
            "tool-a",
            Some("fp:tool-a-2"),
            None,
            || Some(format!("fp:{}", active_a.lock().unwrap())),
            || {
                let live = active_a.lock().unwrap().clone();
                async move { make_accounts("tool-a", &live) }
            },
            |_| {},
            |target| {
                let active = active_a.clone();
                let count = switches_a.clone();
                async move {
                    *active.lock().unwrap() = target;
                    count.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                }
            },
        )
        .await;
        assert_eq!(r2, AutoSwitch::Switched);
        assert_eq!(active_a.lock().unwrap().as_str(), "tool-a-3");
        assert_eq!(switches_a.load(Ordering::SeqCst), 2);

        // When tool-a-3 also hits its limit, all three are exhausted -> NoneAvailable, zero extra switches.
        let r3 = auto_switch_with(
            &ha,
            "tool-a",
            Some("fp:tool-a-3"),
            None,
            || Some(format!("fp:{}", active_a.lock().unwrap())),
            || {
                let live = active_a.lock().unwrap().clone();
                async move { make_accounts("tool-a", &live) }
            },
            |_| {},
            |_| async { panic!("must not switch when all accounts are exhausted") },
        )
        .await;
        assert_eq!(r3, AutoSwitch::NoneAvailable);
        assert_eq!(switches_a.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn untagged_concurrent_hits_deduplicate_within_cooldown() {
        use airband_core::radio::Account;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let kept = Kept::default();
        let ha = kept.harness_auto("tool-a");
        let active = Arc::new(std::sync::Mutex::new("a1".to_string()));
        let count = Arc::new(AtomicUsize::new(0));
        let mut tasks = Vec::new();
        for _ in 0..20 {
            let ha = ha.clone();
            let active = active.clone();
            let active_sw = active.clone();
            let count = count.clone();
            tasks.push(tokio::spawn(async move {
                auto_switch_with(
                    &ha,
                    "tool-a",
                    None,
                    None,
                    || None,
                    || {
                        let live = active.lock().unwrap().clone();
                        async move {
                            vec![
                                Account { id: "a1".into(), harness: "tool-a".into(), live: live == "a1", ..Default::default() },
                                Account { id: "a2".into(), harness: "tool-a".into(), live: live == "a2", ..Default::default() },
                                Account { id: "a3".into(), harness: "tool-a".into(), live: live == "a3", ..Default::default() },
                            ]
                        }
                    },
                    |_| {},
                    |target| async move {
                        *active_sw.lock().unwrap() = target;
                        count.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    },
                )
                .await
            }));
        }
        let mut switched = 0;
        let mut already = 0;
        for t in tasks {
            match t.await.unwrap() {
                AutoSwitch::Switched => switched += 1,
                AutoSwitch::AlreadySwitched => already += 1,
                other => panic!("unexpected outcome: {other:?}"),
            }
        }
        assert_eq!((switched, already, count.load(Ordering::SeqCst)), (1, 19, 1));
    }

    #[test]
    fn pick_alternative_skips_full_and_exhausted_and_prefers_lowest_usage() {
        use airband_core::radio::{Account, Limit};
        let now = Instant::now();
        let accounts = vec![
            Account { id: "live".into(), harness: "h".into(), live: true, ..Default::default() },
            Account { id: "full".into(), harness: "h".into(), limits: vec![Limit { name: "5h".into(), used: 1.0, resets_at: None }], ..Default::default() },
            Account { id: "high".into(), harness: "h".into(), limits: vec![Limit { name: "5h".into(), used: 0.85, resets_at: None }], ..Default::default() },
            Account { id: "unknown".into(), harness: "h".into(), ..Default::default() },
            Account { id: "low".into(), harness: "h".into(), limits: vec![Limit { name: "5h".into(), used: 0.2, resets_at: None }], ..Default::default() },
            Account { id: "other-tool".into(), harness: "other".into(), limits: vec![Limit { name: "5h".into(), used: 0.0, resets_at: None }], ..Default::default() },
        ];
        let mut exhausted = std::collections::HashMap::new();
        assert_eq!(pick_alternative(&accounts, "h", &exhausted, now).map(|a| a.id.as_str()), Some("low"));
        exhausted.insert("id:low".into(), now + Duration::from_secs(60));
        assert_eq!(pick_alternative(&accounts, "h", &exhausted, now).map(|a| a.id.as_str()), Some("unknown"));
        exhausted.insert("id:unknown".into(), now + Duration::from_secs(60));
        assert_eq!(pick_alternative(&accounts, "h", &exhausted, now).map(|a| a.id.as_str()), Some("high"));
        exhausted.insert("id:high".into(), now + Duration::from_secs(60));
        assert_eq!(pick_alternative(&accounts, "h", &exhausted, now), None);
        // Expired exhaustion entry becomes eligible again.
        exhausted.insert("id:low".into(), now - Duration::from_secs(1));
        assert_eq!(pick_alternative(&accounts, "h", &exhausted, now).map(|a| a.id.as_str()), Some("low"));
    }
}
