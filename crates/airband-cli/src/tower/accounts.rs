//! Accounts: the logins the harnesses on this computer can run under, how much of each is used, and switching.
//! The tower only keeps the answer for a while and passes the asking on; what an account is and how it is
//! switched belongs to the harness's adapter (`adapters::accounts`). A radio is told what each account is called
//! and how full it is, never anything that could sign in as it.
use super::*;
use airband_core::radio::{Accounts, UseAccount};

/// How long an answer is good for, and how soon a radio that asks for a fresh one can have another.
const GOOD_FOR: Duration = Duration::from_secs(300);
const FRESH_AFTER: Duration = Duration::from_secs(20);
/// Saved logins are looked at this often even when nobody asks, so one left unused for weeks never lapses.
pub(super) const LOOK_EVERY: Duration = Duration::from_secs(3 * 3600);

#[derive(Default)]
pub(super) struct Kept(Arc<tokio::sync::Mutex<Option<(Instant, Accounts)>>>);

/// The accounts as the tools have them now. `Err` with what to tell him when the reading itself ended without an
/// answer (its thread failed): that is not an empty list, and is not kept as one.
async fn read(names_only: bool) -> Result<Accounts, Accounts> {
    tokio::task::spawn_blocking(move || crate::adapters::read_accounts(names_only)).await.map_err(|_| Accounts { schema: airband_core::schema::Schema::newest(), note: Some("The accounts could not be read just now. Try again in a moment.".into()), ..Accounts::default() })
}

/// Settings can show the list while another radio or the tower is checking usage.
pub(super) async fn names(app: &Arc<App>) -> Accounts {
    if let Ok(kept) = app.accounts.0.try_lock()
        && let Some((_, value)) = kept.as_ref().filter(|(at, _)| at.elapsed() < GOOD_FOR)
    {
        return value.clone();
    }
    read(true).await.unwrap_or_else(|told| told)
}

/// The accounts, from memory when that is recent enough. Held while it is read, so two radios asking at once
/// make one check.
pub(super) async fn list(app: &Arc<App>, fresh: bool) -> Accounts {
    let got = bounded_list(&app.accounts, fresh, Duration::from_secs(5), || read(false)).await;
    if let Some(value) = got { return value }
    let mut value = names(app).await;
    if value.checked_at == 0 {
        let note = "Usage is still being checked. Refresh to see updated usage.";
        value.note = Some(match value.note { Some(previous) => format!("{previous} {note}"), None => note.into() });
    }
    value
}

/// Waiting for an existing check and starting a new one share a single time budget.
/// A slow provider continues to fill the cache after the radio receives the local list.
async fn bounded_list<F, R>(cache: &Kept, fresh: bool, within: Duration, read: F) -> Option<Accounts>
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
    let Ok(kept) = app.accounts.0.try_lock() else { return Vec::new() };
    kept.as_ref().map(|(_, a)| a.accounts.iter().map(|a| a.harness.clone()).collect()).unwrap_or_default()
}

/// Switch, then say how things stand now. An error is words for him.
pub(super) async fn switch(app: &Arc<App>, to: UseAccount) -> Result<Accounts, String> {
    let mut kept = app.accounts.0.lock().await;
    let UseAccount { harness, id } = to;
    let (h, i) = (harness.clone(), id.clone());
    // the swap is done when this returns; the thread it hands back only holds the name in place afterwards
    tokio::task::spawn_blocking(move || crate::adapters::use_account(&h, &i).map(|_holding| ())).await.map_err(|_| "The switch did not finish.".to_string())??;
    app.settings.standby.clear();
    // the account by nothing that names it: its id is his email for a saved login
    log(format!("{harness} now runs as another of his accounts"));
    Ok(match read(false).await {
        Ok(value) => {
            *kept = Some((Instant::now(), value.clone()));
            value
        }
        // switched, and the list could not be read after: none is kept, so the next ask reads it again
        Err(told) => {
            *kept = None;
            told
        }
    })
}


#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_slow_usage_check_returns_control_and_still_fills_the_cache_once() {
        let cache = Kept::default();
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
