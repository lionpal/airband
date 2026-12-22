//! Accounts: the logins the harnesses on this computer can run under, how much of each is used, and switching.
//! The tower only keeps the answer for a while and passes the asking on; what an account is and how it is
//! switched belongs to the harness's adapter (`adapters::accounts`). A radio is told what each account is called
//! and how full it is, never anything that could sign in as it.
use super::*;
use airband_core::radio::{Accounts, UseAccount};

/// How long an answer is good for, and how soon a radio that asks for a fresh one can have another.
const GOOD_FOR: Duration = Duration::from_secs(300);
const FRESH_AFTER: Duration = Duration::from_secs(20);
/// Keep saved logins usable. Checking usage is a separate request from the accounts page.
pub(super) const LOOK_EVERY: Duration = Duration::from_secs(3 * 3600);

#[derive(Default)]
pub(super) struct Kept {
    switching: Arc<tokio::sync::Mutex<()>>,
    usage: std::sync::Mutex<Arc<Usage>>,
    known: std::sync::Mutex<Vec<String>>,
}

// A check that started before a switch can finish, but it can only fill its
// old cache. The switch never waits for a different tool's usage service.
#[derive(Default)]
struct Usage(Arc<tokio::sync::Mutex<Option<(Instant, Accounts)>>>, Coming);

impl Kept {
    fn current(&self) -> Arc<Usage> {
        crate::lock::held(&self.usage).clone()
    }

    fn switched(&self) {
        *crate::lock::held(&self.usage) = Arc::default();
    }
}

/// The accounts that have answered so far, grouped by tool.
type Coming = Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<airband_core::radio::Account>>>>;

/// Keep saved logins usable and the launcher list current without fetching allowances.
pub(super) async fn maintain(app: Arc<App>) {
    let _ = tokio::task::spawn_blocking(move || {
        let local = crate::adapters::read_accounts(true);
        *crate::lock::held(&app.accounts.known) = local.accounts.into_iter().map(|a| a.harness).collect();
        crate::adapters::logins::keep_saved();
    }).await;
}

/// Record each account as it answers, even while others of the same tool are outstanding.
async fn read_all(coming: Coming, first: Arc<tokio::sync::Notify>) -> Result<Accounts, Accounts> {
    coming.lock().unwrap().clear();
    tokio::task::spawn_blocking(move || {
        crate::adapters::read_accounts_each(false, &|account| {
            coming.lock().unwrap().entry(account.harness.clone()).or_default().push(account.clone());
            if !account.limits.is_empty() || account.problem.is_some() {
                first.notify_one();
            }
        })
    })
    .await
    .map_err(|_| Accounts { schema: airband_core::schema::Schema::newest(), note: Some("The accounts could not be read just now. Try again in a moment.".into()), ..Accounts::default() })
}

/// Only copy matching usage onto local names. A zero checked_at means the list is incomplete.
fn with_coming(mut value: Accounts, coming: &Coming) -> Accounts {
    let coming = coming.lock().unwrap();
    for a in &mut value.accounts {
        if let Some(read) = coming.get(&a.harness).and_then(|of| of.iter().find(|r| r.id == a.id)) {
            (a.limits, a.problem) = (read.limits.clone(), read.problem.clone());
        }
    }
    value
}

/// The accounts as the tools have them now. `Err` with what to tell him when the reading itself ended without an
/// answer (its thread failed): that is not an empty list, and is not kept as one.
async fn read(names_only: bool) -> Result<Accounts, Accounts> {
    tokio::task::spawn_blocking(move || crate::adapters::read_accounts(names_only)).await.map_err(|_| Accounts { schema: airband_core::schema::Schema::newest(), note: Some("The accounts could not be read just now. Try again in a moment.".into()), ..Accounts::default() })
}

/// Settings can show the list while another radio or the tower is checking usage.
pub(super) async fn names(app: &Arc<App>) -> Accounts {
    let usage = app.accounts.current();
    if let Ok(kept) = usage.0.try_lock()
        && let Some((_, value)) = kept.as_ref().filter(|(at, _)| at.elapsed() < GOOD_FOR)
    {
        return value.clone();
    }
    with_coming(read(true).await.unwrap_or_else(|told| told), &usage.1)
}

/// The accounts, from memory when that is recent enough. Held while it is read, so two radios asking at once
/// make one check.
pub(super) async fn list(app: &Arc<App>, fresh: bool) -> Accounts {
    let usage = app.accounts.current();
    if let Some(value) = check_usage(&usage, fresh).await
        && Arc::ptr_eq(&usage, &app.accounts.current())
    {
        return value;
    }
    let mut value = names(app).await;
    if value.checked_at == 0 {
        let note = "Checking remaining usage.";
        value.note = Some(match value.note { Some(previous) => format!("{previous} {note}"), None => note.into() });
    }
    value
}

async fn check_usage(usage: &Usage, fresh: bool) -> Option<Accounts> {
    let coming = usage.1.clone();
    let first = Arc::new(tokio::sync::Notify::new());
    let signal = first.clone();
    // Give results arriving together a chance to share one reply. The check
    // continues in bounded_list's task after an early reply.
    tokio::select! {
        result = bounded_list(usage, fresh, Duration::from_secs(5), || read_all(coming, signal)) => result,
        _ = async { first.notified().await; tokio::time::sleep(Duration::from_millis(150)).await } => None,
    }
}

/// Waiting for an existing check and starting a new one share a single time budget.
/// A slow provider continues to fill the cache after the radio receives the local list.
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

/// Before a new agent starts signed in as the account `id` (of `tool`, when he picked one): that account's tool
/// switched to it when it is not the one in use. The tool it is of, or words for him.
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

/// The tools with an account, as last read. Never reads them: what is not kept is nothing.
pub(super) fn tools_signed_in(app: &App) -> Vec<String> {
    let usage = app.accounts.current();
    if let Ok(kept) = usage.0.try_lock() && let Some((_, value)) = kept.as_ref() {
        return value.accounts.iter().map(|a| a.harness.clone()).collect();
    }
    crate::lock::held(&app.accounts.known).clone()
}

/// Switch, then say how things stand now. An error is words for him.
pub(super) async fn switch(app: &Arc<App>, to: UseAccount) -> Result<Accounts, String> {
    let guard = app.accounts.switching.clone().try_lock_owned()
        .map_err(|_| "An account switch is already in progress. No second switch was started.".to_string())?;
    let UseAccount { harness, id } = to;
    let tower = app.clone();
    let started = Instant::now();
    // Keep the guard and invalidate the old answer even if the caller disconnects.
    // The thread returned by use_account only keeps the name in place afterwards.
    let mut local = tokio::task::spawn_blocking(move || {
        let _guard = guard;
        let _holding = crate::adapters::use_account(&harness, &id)?;
        tower.settings.standby.clear();
        tower.accounts.switched();
        log(format!("{harness} now runs as another of his accounts ({} ms)", started.elapsed().as_millis()));
        let now = crate::adapters::read_accounts(true);
        *crate::lock::held(&tower.accounts.known) = now.accounts.iter().map(|a| a.harness.clone()).collect();
        Ok::<_, String>(now)
    }).await.map_err(|_| "Check which account is in use. The switch could not be confirmed.".to_string())??;
    // A switch does not ask the providers for usage.
    let note = "Switched. Refresh to check usage.";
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
        // the tool that answered has its usage; the one still asked, and an account it did not read, have none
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
