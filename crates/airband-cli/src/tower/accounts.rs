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
pub(super) struct Kept(Arc<tokio::sync::Mutex<Option<(Instant, Accounts)>>>, Coming);

/// The usage of each tool that has answered the check under way, by tool: what a radio is shown of it while
/// the other tools are still asked. Emptied as a check starts.
type Coming = Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<airband_core::radio::Account>>>>;

/// The full check: every tool asked at once, each one's accounts put in `coming` as it answers.
async fn read_all(coming: Coming) -> Result<Accounts, Accounts> {
    coming.lock().unwrap().clear();
    tokio::task::spawn_blocking(move || {
        crate::adapters::read_accounts_each(false, &|tool, accounts| {
            coming.lock().unwrap().insert(tool.to_string(), accounts.to_vec());
        })
    })
    .await
    .map_err(|_| Accounts { schema: airband_core::schema::Schema::newest(), note: Some("The accounts could not be read just now. Try again in a moment.".into()), ..Accounts::default() })
}

/// The local list with the usage that has come so far put on it: each account of a tool that has answered
/// takes what was read of it. `checked_at` stays as it was (0 for a local list), so a radio knows more is coming.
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
    if let Ok(kept) = app.accounts.0.try_lock()
        && let Some((_, value)) = kept.as_ref().filter(|(at, _)| at.elapsed() < GOOD_FOR)
    {
        return value.clone();
    }
    with_coming(read(true).await.unwrap_or_else(|told| told), &app.accounts.1)
}

/// The accounts, from memory when that is recent enough. Held while it is read, so two radios asking at once
/// make one check.
pub(super) async fn list(app: &Arc<App>, fresh: bool) -> Accounts {
    let coming = app.accounts.1.clone();
    let got = bounded_list(&app.accounts, fresh, Duration::from_secs(5), || read_all(coming)).await;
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
