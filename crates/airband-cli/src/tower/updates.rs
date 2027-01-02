//! The tower's side of updating itself ([`crate::update`]): it looks soon after it starts and every quarter
//! hour after, or when `airband update now` asks, and puts a release it took in place only once no agent is working
//! or waiting on his answer and no radio is on a call. It never interrupts work: it waits.
use super::*;
use airband_core::update as rules;

/// How often the job wakes: to see whether it is time to look, whether he asked, and whether the agents are done.
const TICK: Duration = Duration::from_secs(60);
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How seldom another computer asking for what this airband does not know makes it look early: once in ten minutes at most.
const NEWER_PEER_EVERY: u64 = 10 * 60;

/// Asked by [`a_peer_is_newer`]: look at the next minute.
static PEER_NEWER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// When a newer computer last made it look early (seconds since 1970; 0 never).
static PEER_NEWER_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Another of his computers asked for something this airband does not know, so that one is newer: look for an
/// update at the next minute, rather than as much as a day later, since what it asks works only once both are
/// on it. At most once in ten minutes. What is found is put in place as any update is.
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
    tell_of_hangs(app, &dir);
    if crate::update::guard::started_by_the_system(&dir) {
        // the guard is started whether or not this could be kept
        if let Err(why) = crate::update::guard::say_which(&dir) {
            log(format!("update: which process this tower is could not be kept for its guard: {why}"));
        }
        let (dir, mut said) = (dir.clone(), None);
        app.tasks.thread("the guard kept running", TICK, move || {
            let why = crate::update::guard::start(&dir).err();
            if why != said {
                if let Some(why) = &why {
                    log(format!("update: nothing sees that this tower goes on answering: {why}"));
                }
                said = why;
            }
        });
    }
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

/// He is told, once, that the tower hung and was started again since he was last told, and of a version put back.
fn tell_of_hangs(app: &Arc<App>, dir: &std::path::Path) {
    if crate::update::state(dir).hung.iter().all(|h| h.told) {
        return;
    }
    let news = crate::update::change_state(dir, |s| {
        let news: Vec<rules::Hung> = s.hung.iter().filter(|h| !h.told).cloned().collect();
        s.hung.iter_mut().for_each(|h| h.told = true);
        news
    });
    let Ok(news) = news else { return };
    let Some(said) = hangs_said(&config::station(&app.cfg()), &news) else { return };
    let mut inner = app.change();
    let id = config::random_hex(8);
    inner.record(Entry { id: id.clone(), from: "airband".into(), kind: Some(Kind::Report), short: Some(said.clone()), full: said, ..Entry::default() });
    push::consider(app, &mut inner, &id);
    inner.tell();
}

/// What he is told of these hangs, the newest last: nothing when there are none.
fn hangs_said(computer: &str, news: &[rules::Hung]) -> Option<String> {
    news.last()?;
    let back = news.iter().rev().find_map(|h| Some((h.version.as_deref(), h.back_to.as_deref()?)));
    Some(match back {
        Some((Some(bad), to)) => format!("airband {bad} kept freezing on {computer}, so it went back to {to}. It is running again."),
        Some((None, to)) => format!("airband kept freezing on {computer}, so it went back to {to}. It is running again."),
        None => format!("airband froze on {computer} and restarted itself. It is running again."),
    })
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
                // one found again while it waits keeps its place: the waits are counted from the first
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
    rules::busy(&agents, inner.connected(), inner.answering.taken_within(Duration::from_secs(rules::ANSWERING_WAIT_MOST)), waited)
}

fn random() -> u64 {
    u64::from_str_radix(&crate::config::random_hex(8), 16).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::agent::{self, Event};

    /// He is told once of a hang, and which version was put back when one was.
    #[tokio::test]
    async fn he_is_told_once_that_the_tower_hung() {
        let app = crate::tower::http::tests::app("told-of-hangs");
        let dir = std::env::temp_dir().join(format!("airband-hangs-{}", config::random_hex(6)));
        tell_of_hangs(&app, &dir);
        assert!(app.read().log.is_empty(), "nothing happened");
        crate::update::change_state(&dir, |s| s.hung(Some("9.9.9"), 5)).unwrap();
        tell_of_hangs(&app, &dir);
        tell_of_hangs(&app, &dir);
        assert_eq!(app.read().log.len(), 1);
        let hung = rules::Hung { version: Some("9.9.9".into()), at: 6, back_to: Some("9.9.8".into()), told: false };
        assert_eq!(hangs_said("Shop", &[hung]).unwrap(), "airband 9.9.9 kept freezing on Shop, so it went back to 9.9.8. It is running again.");
    }

    #[test]
    fn a_newer_computer_makes_it_look_early_once_in_ten_minutes_at_most() {
        assert!(super::look_early(0, 1_000_000), "never before");
        assert!(!super::look_early(1_000_000, 1_000_000 + 9 * 60), "within ten minutes");
        assert!(super::look_early(1_000_000, 1_000_000 + 10 * 60), "ten minutes on");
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
