//! Posting an event to the tower: kept in a folder while the tower is away, and handed over when it is back.
use super::*;

/// What came of posting an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Posted {
    /// The tower took it.
    Taken,
    /// The tower read it and refused it, saying why. Kept, it would only be refused again.
    Refused(String),
    /// The tower did not answer, and it is kept to be handed over when the tower is back.
    Kept,
    /// The tower did not answer, and it could not be kept.
    Lost,
}

/// Post one event to the tower on this machine. One the tower did not answer (it is being restarted or
/// updated) is kept in a folder and handed over when the tower is back: a report is not lost because it was
/// made in those few seconds.
pub(crate) fn post(event: &AgentEvent) -> Posted {
    match send(event) {
        Sent::Taken => Posted::Taken,
        Sent::Refused(why) => Posted::Refused(why),
        Sent::NoAnswer if worth_spooling(&event.event) => spool(&config::dir().join("spool"), event),
        Sent::NoAnswer => Posted::Lost,
    }
}

/// Progress events are only useful live: replaying one later from the spool can arrive after the turn's final
/// answer and mark an idle session busy again.
pub(super) fn worth_spooling(event: &airband_core::agent::Event) -> bool {
    !matches!(
        event,
        airband_core::agent::Event::Working
            | airband_core::agent::Event::Activity { .. }
            | airband_core::agent::Event::Subagent { .. }
            | airband_core::agent::Event::Helpers { .. }
    )
}

/// What came of handing an event to the tower.
pub(super) enum Sent {
    Taken,
    Refused(String),
    NoAnswer,
}

/// The most events kept for the tower at once.
const KEPT_MOST: usize = 500;
/// How long the tower has to take an event before it is kept for later.
const TAKEN_WITHIN: Duration = Duration::from_millis(5000);
/// A kept event older than this is thrown away: no longer news to act on.
const NEWS_FOR: Duration = Duration::from_secs(600);

/// Keep an event the tower did not take in `dir`, under a name that sorts by when it was made. A full folder
/// ([`KEPT_MOST`] waiting), a progress-only event, or a folder that cannot be written keeps nothing.
pub(super) fn spool(dir: &std::path::Path, event: &AgentEvent) -> Posted {
    if !worth_spooling(&event.event) {
        return Posted::Lost;
    }
    let Ok(()) = airband_io::files::make_folder(dir) else { return Posted::Lost };
    let Ok(waiting) = airband_io::files::entries(dir).map(|d| d.iter().filter(|p| spooled(p)).count()) else { return Posted::Lost };
    if waiting >= KEPT_MOST {
        return Posted::Lost;
    }
    let Ok(at) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else { return Posted::Lost };
    let Ok(body) = serde_json::to_vec(event) else { return Posted::Lost };
    match config::write_private(&dir.join(format!("{:020}-{}.json", at.as_nanos(), config::random_hex(4))), body) {
        Ok(_) => Posted::Kept,
        Err(_) => Posted::Lost,
    }
}

pub(super) fn send(event: &AgentEvent) -> Sent {
    let Ok(Some(reach)) = config::reach() else { return Sent::NoAnswer };
    match TowerHere::reached(&reach, TAKEN_WITHIN).call::<at::Events>(None, &Nothing {}, Some(event)) {
        Ok(Said::Took(_)) => Sent::Taken,
        // it read the event and said no, saying why; one it cannot take now is kept for later
        Ok(Said::No(no)) if (400..500).contains(&no.status()) => Sent::Refused(no.reason().map_or_else(|| format!("it answered {}", no.status()), String::from)),
        // not there, not answering in time, or failing itself: kept for when it is back. One that took it and
        // answered too late hands it over twice, and the tower takes each event once, by its id.
        _ => Sent::NoAnswer,
    }
}

/// Why the tower did not take a kept event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Untaken {
    /// It read it and said no, saying why: kept, it would only be refused again.
    Refused(String),
    /// It could not take it just now (it could not write it down): it is kept, with those after it, for the next
    /// look.
    NotNow,
}

/// The tower takes what was kept for it, oldest first, by `take`: it is the tower that calls this, and it
/// takes each as it takes any event. One it refuses is let go, as one posted to it then would have been, so
/// it never holds up the rest; one it cannot take just now is kept, and so is the rest, in order, for the next
/// look. Something kept for more than ten minutes, or that does not read, is thrown away: the tower was away
/// for longer than an update takes, and what an agent said then is no longer news to act on.
pub(crate) fn drain_spool(take: impl Fn(AgentEvent) -> Result<(), Untaken>) {
    drain(&config::dir().join("spool"), take)
}
/// An event kept whole, by the name `spool` gives it. A file still being written is hidden beside it under
/// another name (`airband_io::files`), and is neither counted nor taken: its writer gives it its name when whole.
pub(super) fn spooled(path: &std::path::Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| !n.starts_with('.') && n.ends_with(".json"))
}

/// A file a hook was still writing when it was ended lies in the folder for ever under its hidden name: no
/// writer will give it its name, and nothing takes it. One older than this was left so.
const LEFT_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// The tower, as it starts, throws away what hooks left half written in the folder long ago, and says how many.
pub(crate) fn sweep_spool() -> usize {
    sweep(&config::dir().join("spool"))
}

/// A file some writer has not yet given its name ([`airband_io::files`] writes each beside its place as
/// `.<name>.part-<random>`).
fn being_written(path: &std::path::Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.') && n.rsplit_once(".part-").is_some_and(|(whole, _)| whole.ends_with(".json")))
}

/// Remove from `dir` each file still under a writer's hidden name that was last written more than a day ago, and
/// say how many went. One written since is its writer's: a hook may be writing it now.
pub(super) fn sweep(dir: &std::path::Path) -> usize {
    let left = airband_io::files::entries(dir).unwrap_or_default().into_iter().filter(|p| being_written(p) && airband_io::files::age(p).is_some_and(|age| age > LEFT_FOR));
    left.filter(|path| airband_io::files::remove(path).is_ok()).count()
}

/// The timestamp in milliseconds embedded in a spooled file name (`<nanos>-<hex>.json`), when present.
fn spooled_at_ms(path: &std::path::Path) -> Option<u64> {
    let name = path.file_name()?.to_str()?;
    let (nanos, _) = name.split_once('-')?;
    let ms = nanos.parse::<u128>().ok()? / 1_000_000;
    u64::try_from(ms).ok().filter(|&ms| ms > 0)
}

pub(super) fn drain(dir: &std::path::Path, take: impl Fn(AgentEvent) -> Result<(), Untaken>) {
    let Ok(mut kept) = airband_io::files::entries(dir).map(|d| d.into_iter().filter(|p| spooled(p)).collect::<Vec<_>>()) else { return };
    kept.sort();
    for path in kept {
        let old = airband_io::files::age(&path).is_some_and(|age| age > NEWS_FOR);
        if let Some(mut event) = airband_io::files::read_bytes(&path).ok().flatten().and_then(|b| serde_json::from_slice::<AgentEvent>(&b).ok()).filter(|_| !old)
            && worth_spooling(&event.event)
        {
            if event.at.is_none() {
                event.at = spooled_at_ms(&path);
            }
            match take(event) {
                Ok(()) => {}
                Err(Untaken::Refused(why)) => eprintln!("airband: a kept report was refused: {why}"),
                Err(Untaken::NotNow) => return,
            }
        }
        airband_io::files::remove(&path).ok();
    }
}
