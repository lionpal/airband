//! The chat as a radio follows it: a page of it at a time, from the change it last had, held open until there is
//! something new. Following the whole chat is what has the tower read what agents say ([`App::readers`]).
use super::*;
use airband_core::radio::{InVersion, wire};

/// The bytes left for a feed in this relay reply. Direct requests have no such limit.
#[derive(Clone, Copy)]
pub(super) struct PageBytes(pub usize);

/// One request for the whole chat, for as long as it is open.
struct Reading(Arc<App>);

impl Drop for Reading {
    fn drop(&mut self) {
        self.0.readers.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// The most lines one request for the chat is given, so it fits any count of lines; and how many one that says
/// neither how many nor since when is given.
const LINES_MOST: u32 = 200;
const LINES_FIRST: u32 = 50;

/// One page of the chat for `radio`, held open until there is something new for it or the wait is over.
///
/// `since=<rev>` is how a radio follows it: everything new or changed after that change count, oldest change
/// first, and the count to pass next time. A message changes when its short version is made or its sender is
/// renamed, so a radio always ends up with the current form of every line. `since=0` is a radio starting from
/// nothing: it gets the newest lines.
/// With no `since`, `after=<seq>` gives the lines added after that position, and never a change to an earlier one.
/// A query with a number that is not one is refused, never read as none. `wait` is held to
/// [`wire::FeedQuery::WAIT_MOST`].
pub(super) async fn page(app: &Arc<App>, radio: &str, q: wire::FeedQuery, version: u32, budget: Option<PageBytes>) -> Feed {
    let until = tokio::time::Instant::now() + q.wait_for();
    // all of it, or one team's (`team`, its id), or one agent's (`agent`, its id)
    let wire::FeedQuery { team, agent, since, after, limit, roster: roster_seen, .. } = q;
    // A radio that is showing the chat has everything up to the change count it asks from: nothing up to there
    // needs a notification on that radio. One that says the chat is not in front of him is following it
    // without showing it, and is told nothing by that.
    if let Some(since) = since {
        let mut inner = app.change();
        // never past what exists: a count from another tower's chat says nothing about this one's
        let has = since.min(inner.rev());
        let call = inner.unkept().call(radio);
        if call.presence.showing_chat() {
            call.has = call.has.max(has);
            // what it now has on screen is not sent to it again in newer words
            crate::tower::push::read_on(app, &inner, radio);
        }
    }
    // while a request for the whole chat is open, what agents say is read by it
    let _reading = (team.is_none() && agent.is_none()).then(|| {
        app.readers.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Reading(app.clone())
    });
    let limit = limit.unwrap_or(if since.is_some() { LINES_MOST } else { LINES_FIRST }).clamp(1, LINES_MOST) as usize;
    // agents that have gone are let go before the first look; after it, this waits on changes and only looks
    app.reap();
    let mut changes = app.watch_changes();
    // whether an agent with no way in can be taken over goes by this computer's launchers
    let holding = crate::tower::held::Holding::of(&app.cfg());
    loop {
        // the lines to send, and the change count this answer is good up to
        let changed = *changes.borrow();
        let (hits, upto, roster_same, settled, look_again): (Vec<Entry>, u64, bool, bool, Option<tokio::time::Instant>) = {
            let inner = app.read();
            // only a radio that has a roster asks whether it is still the one: the first answer carries it anyway
            let (roster_same, look_again) = match roster_seen {
                None => (true, None),
                Some(seen) => {
                    let (roster, as_now) = inner.roster_seen(&holding, changed);
                    (seen == roster.rev, (!as_now).then(|| tokio::time::Instant::from_std(roster.again)))
                }
            };
            let settled = !inner.settled_for(radio, since).is_empty();
            let team_id = team.clone();
            let wanted = |e: &&Entry| inner.in_view(e, team_id.as_ref(), agent.as_ref().map(|a| a.as_str()));
            match since {
                Some(0) | None => {
                    let hits: Vec<&Entry> = inner.log.iter().filter(|e| e.seq > after).filter(wanted).collect();
                    (hits[hits.len().saturating_sub(limit)..].iter().map(|e| (*e).clone()).collect(), inner.rev(), roster_same, settled, look_again)
                }
                Some(since) => {
                    let mut hits: Vec<&Entry> = inner.log.iter().filter(|e| e.rev > since).filter(wanted).collect();
                    hits.sort_by_key(|e| e.rev);
                    // more changed than fits: send the earliest, and say only how far that goes
                    let upto = if hits.len() > limit { hits[limit - 1].rev } else { inner.rev() };
                    (hits.into_iter().take(limit).cloned().collect(), upto, roster_same, settled, look_again)
                }
            }
        };
        // nothing new: woken when the state changes, and only then looked at again, until the hold is over
        // a roster that was not as the state is now is looked at again when it may be made again
        if hits.is_empty() && roster_same && !settled {
            let wake = look_again.map_or(until, |again| again.min(until));
            if tokio::time::timeout_at(wake, changes.changed()).await.is_ok() || wake < until {
                continue;
            }
        }
        // Someone is reading, so the short versions are worth making. When this radio has settled answers waiting
        // (e.g. "Sending..." on the phone), never hold the feed behind slow summarization: judge in the background
        // so his send settles at once. Otherwise wait briefly before returning and streaming summaries as they finish.
        const FEED_JUDGE_WITHIN: Duration = Duration::from_secs(2);
        let mut unjudged: Vec<Entry> = hits.iter().filter(|e| e.short.is_none() && !e.his).cloned().collect();
        if !unjudged.is_empty() {
            let latest: HashSet<String> = {
                let mut by_agent: HashMap<Option<String>, String> = HashMap::new();
                unjudged.iter().for_each(|e| {
                    by_agent.insert(e.agent.clone(), e.id.clone());
                });
                by_agent.into_values().collect()
            };
            unjudged.sort_by_key(|e| (!latest.contains(&e.id), std::cmp::Reverse(e.seq)));
            if settled {
                judge_later(app, unjudged);
            } else {
                let later = unjudged.split_off(unjudged.len().min(JUDGE_NOW));
                judge_later(app, later);
                // marked as being judged, like every other judging: two readers of the feed pay for a line once;
                // break out immediately if a settled send arrives for this radio while judging runs in the background.
                let wait_settled = async {
                    while app.read().settled_for(radio, since).is_empty() {
                        if changes.changed().await.is_err() {
                            std::future::pending::<()>().await;
                        }
                    }
                };
                tokio::select! {
                    _ = tokio::time::timeout(FEED_JUDGE_WITHIN, judge_for_request(app, unjudged.into_iter().map(|e| e.id).collect())) => {}
                    _ = wait_settled => {}
                }
            }
        }
        let inner = app.read();
        // if the only changes since this answer was started are to the lines in it (their short versions were
        // just made), it is good up to now, and the radio is not sent the same lines again next time
        let sent: HashSet<&String> = hits.iter().map(|e| &e.id).collect();
        let whole = hits.len() < limit || matches!(since, Some(0) | None);
        let upto = if whole && inner.log.iter().filter(|e| e.rev > upto).all(|e| sent.contains(&e.id)) { inner.rev() } else { upto };
        let open = inner.open_ids();
        let roster = inner.roster_seen(&holding, *changes.borrow()).0;
        let messages: Vec<Message> = hits
            .iter()
            .map(|hit| {
                // as it is now: it may just have been given its short version
                let mut m = inner.message(inner.log.iter().find(|e| e.id == hit.id).unwrap_or(hit));
                m.open = open.contains(m.id.as_str());
                m
            })
            .collect();
        let feed = Feed { schema: airband_core::schema::Schema::newest(), rev: upto, messages, roster: roster.entries.clone(), roster_rev: roster.rev, reads: { let r = app.settings.reader(); r.offer(crate::providers::Job::Summary).map(|(_, o)| o.label.clone()).unwrap_or_default() }, direct: crate::lock::held(&app.listening).iter().map(|a| config::direct_url(*a, app.cfg().port)).collect(), seq: inner.seq(), open: open.into_iter().collect(), quick: airband_core::radio::quick_defaults().into_iter().chain(app.cfg().quick.iter().cloned()).collect(), station: config::station(&app.cfg()), model: config::model(), reads_failed: app.settings.failed(), reading: Some(judge::reads_now(&app.settings)), answers: inner.settled_for(radio, since), log: inner.log_id.clone(), engine_on: true, links: crate::tower::peers::links(app) };
        drop(inner);
        let mut feed = feed.in_version(version);
        if let Some(bytes) = budget {
            fit_page(&mut feed, &hits, since, bytes);
        }
        return feed;
    }
}


/// A new radio gets the newest lines, just as with a smaller line limit. A returning one gets
/// changes in order and asks for the rest from the last change this page actually carries.
fn fit_page(feed: &mut Feed, hits: &[Entry], since: Option<u64>, PageBytes(limit): PageBytes) {
    fn bytes(value: &impl serde::Serialize) -> usize {
        serde_json::to_vec(value).expect("a feed writes").len()
    }

    let mut messages = std::mem::take(&mut feed.messages);
    let mut left = limit.saturating_sub(bytes(feed));
    // Task lists can dwarf the roster itself. Keep every agent and its state when space is tight.
    if left < 16 * 1024 {
        for agent in &mut feed.roster {
            agent.tasks.clear();
            agent.doing = None;
        }
        left = limit.saturating_sub(bytes(feed));
    }
    let changes = since.is_some_and(|rev| rev != 0);
    if !changes {
        messages.reverse();
    }
    for mut message in messages {
        let comma = usize::from(!feed.messages.is_empty());
        let mut size = bytes(&message) + comma;
        if size > left && feed.messages.is_empty() {
            // A single long paste must not block the next page. The full text stays on the tower.
            let short = airband_core::prose::clip(&message.text, 512);
            if short != message.text {
                message.text = short;
                message.long = true;
                message.whole = false;
            }
            size = bytes(&message);
        }
        if size > left {
            if feed.messages.is_empty() {
                // Even one line cannot fit. Keep it so the relay reports the size error instead of
                // advancing past a line the radio never received.
                feed.messages.push(message);
            } else if changes {
                // Use the revision used to sort the hits. A summary may have changed it since.
                feed.rev = hits[feed.messages.len() - 1].rev;
            }
            break;
        }
        left -= size;
        feed.messages.push(message);
    }
    if !changes {
        feed.messages.reverse();
    }
}
