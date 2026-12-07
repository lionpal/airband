//! The tower's side of updating itself ([`crate::update`]): it looks soon after it starts and about once a day
//! after, or when `airband update now` asks, and puts a release it took in place only once no agent is working
//! or waiting on his answer and no radio is on a call. It never interrupts work: it waits.
use super::*;
use airband_core::update as rules;

/// How often the job wakes: to see whether it is time to look, whether he asked, and whether the agents are done.
const TICK: Duration = Duration::from_secs(60);
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How seldom another computer asking for what this airband does not know makes it look early: once an hour at most.
const NEWER_PEER_EVERY: u64 = 60 * 60;

/// Asked by [`a_peer_is_newer`]: look at the next minute.
static PEER_NEWER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// When a newer computer last made it look early (seconds since 1970; 0 never).
static PEER_NEWER_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Another of his computers asked for something this airband does not know, so that one is newer: look for an
/// update at the next minute, rather than as much as a day later, since what it asks works only once both are
/// on it. At most once an hour. What is found is put in place as any update is, once no agent is busy.
pub(in crate::tower) fn a_peer_is_newer() {
    use std::sync::atomic::Ordering::Relaxed;
    let now = now_secs();
    if look_early(PEER_NEWER_AT.load(Relaxed), now) {
        PEER_NEWER_AT.store(now, Relaxed);
        PEER_NEWER.store(true, Relaxed);
    }
}

/// Whether a newer computer, last making this one look at `last` (0 never), makes it look again at `now`.
fn look_early(last: u64, now: u64) -> bool {
    last == 0 || now.saturating_sub(last) >= NEWER_PEER_EVERY
}

/// Start looking, unless this tower never updates itself (then it says why, once).
pub(super) fn start(app: &Arc<App>) {
    let dir = config::dir();
    crate::update::on_start(&dir, VERSION);
    let key = airband_core::release::key();
    if let Some(why) = crate::update::never(&dir, key) {
        log(format!("update: {why}"));
        return;
    }
    let now = now_secs();
    let next = rules::next_look(crate::update::state(&dir).checked_at, now, now, random());
    let mut job = Job { next, staged: None, said: None };
    let held = app.clone();
    app.tasks.thread("updates", TICK, move || job.tick(&held, &dir, key));
}

struct Job {
    /// When to look next, in seconds since 1970.
    next: u64,
    /// A release taken and tried, waiting for the agents to be done, and since when (seconds since 1970).
    staged: Option<(crate::update::Staged, u64)>,
    /// What was said last of waiting or of being off, so it is said once, not each minute.
    said: Option<String>,
}

impl Job {
    fn tick(&mut self, app: &Arc<App>, dir: &std::path::Path, key: Option<[u8; 32]>) {
        let cfg = app.cfg();
        if cfg.updates_off {
            self.once("updates are turned off here (airband update on)".into());
            self.staged = None;
            return;
        }
        // one put in place is being watched: nothing more until that is over
        if crate::update::state(dir).trying.is_some() {
            crate::update::settle(dir, VERSION, false);
            return;
        }
        let asked = crate::update::now_asked(dir);
        let now_asked = asked.exists();
        if now_asked {
            airband_io::files::remove(&asked).ok();
        }
        let peer_newer = PEER_NEWER.swap(false, std::sync::atomic::Ordering::Relaxed);
        if peer_newer && self.staged.is_none() {
            log("update: another of your computers asked for something this version does not know, so looking for a newer one now");
        }
        let now_asked = now_asked || peer_newer && self.staged.is_none();
        let now = now_secs();
        if now_asked || now >= self.next {
            self.next = now + rules::LOOK_EVERY - rules::LOOK_JITTER + random() % (2 * rules::LOOK_JITTER);
            let facts = crate::update::Facts { version: VERSION.into(), radios: reached::spoken(&cfg).unwrap_or_default() };
            match crate::update::look(dir, &crate::update::Site::new(crate::update::SITE), key, &facts) {
                // one found again while it waits keeps its place: the wait for a call is counted from the first
                Ok(Some(staged)) => {
                    let since = self.staged.as_ref().filter(|(s, _)| s.version == staged.version).map_or(now, |(_, at)| *at);
                    self.staged = Some((staged, since));
                }
                Ok(None) => {}
                Err(why) => log(format!("update: {why}")),
            }
            self.said = None;
        }
        let Some((staged, since)) = &self.staged else { return };
        if let Some(busy) = busy(app, now.saturating_sub(*since)) {
            self.once(format!("{} is ready; waiting, as {busy}", staged.version));
            return;
        }
        match crate::update::install(dir, staged, VERSION, crate::update::start_watcher) {
            Ok(()) => crate::update::ask_restart(),
            Err(why) => crate::update::say(dir, &format!("{} was not put in place: {why}", staged.version)),
        }
        self.staged = None;
    }

    fn once(&mut self, line: String) {
        if self.said.as_ref() != Some(&line) {
            crate::update::say(&config::dir(), &line);
            self.said = Some(line);
        }
    }
}

/// What keeps the tower from starting again now, if anything.
fn busy(app: &App, waited: u64) -> Option<rules::Busy> {
    let inner = app.read();
    let open = inner.open_ids();
    let agents: Vec<(String, airband_core::radio::AgentState)> = inner.sessions.iter().map(|s| (s.callsign.text(), inner.state_of(s, &open))).collect();
    rules::busy(&agents, inner.connected(), inner.answering.len(), waited)
}

fn random() -> u64 {
    u64::from_str_radix(&crate::config::random_hex(8), 16).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::agent::{self, Event};

    #[test]
    fn a_newer_computer_makes_it_look_early_once_an_hour_at_most() {
        assert!(super::look_early(0, 1_000_000), "never before");
        assert!(!super::look_early(1_000_000, 1_000_000 + 59 * 60), "within the hour");
        assert!(super::look_early(1_000_000, 1_000_000 + 60 * 60), "an hour on");
        assert!(!super::look_early(1_000_000, 10), "a clock set back does not make it look");
    }

    /// A release ready to go in waits while an agent works, and goes in once it is done.
    #[tokio::test]
    async fn an_update_waits_while_an_agent_is_working() {
        let app = crate::tower::http::tests::app("update-waits");
        assert_eq!(busy(&app, 0), None, "nothing here: it may start again");
        let a = agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "claude-code") };
        let ev = |event| airband_core::agent::AgentEvent::new(a.clone(), event);
        intake::take(&app, ev(Event::Checkin)).unwrap();
        intake::take(&app, ev(Event::Working)).unwrap();
        assert!(matches!(busy(&app, 0), Some(rules::Busy::Working(_))), "{:?}", busy(&app, 0));
        app.change().session("a").unwrap().active_at = 0;
        assert_eq!(busy(&app, 0), None, "its turn is long over");
    }
}
