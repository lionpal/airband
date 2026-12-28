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
}
