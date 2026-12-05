//! The record of how each request went, kept for the connection screen.
use super::*;

/// The trail of one computer, kept in its file on this device: one for the computer, shared by every
/// connection to it, so only one copy of the file is ever written.
pub(crate) struct Trail {
    pub(super) lines: Mutex<Lines>,
    file: crate::kept::File<Lines>,
    /// The last try each way since the app opened, whether it worked or not: what the connection screen draws.
    latest: Mutex<std::collections::HashMap<Way, Step>>,
    /// The kind of device it is kept on, for what it says when it could not be read or kept.
    on: crate::engines::DeviceKind,
}

/// What `trail.json` holds (`airband.kept.trail/1`). Version 0, from before versions, was the list of lines
/// alone.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Lines {
    pub(crate) lines: std::collections::VecDeque<Line>,
}
impl airband_core::schema::Versioned for Lines {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.trail", oldest: 0, newest: 1 };
}
impl airband_io::kept::Keepable for Lines {
    fn older(_: u32, kept: serde_json::Value) -> serde_json::Result<Self> {
        Ok(Lines { lines: serde_json::from_value(kept)? })
    }
}

impl Trail {
    /// `file` is where it is kept between launches; nothing keeps it in memory only. `on`: the kind of device.
    pub(crate) fn open(file: Option<std::path::PathBuf>, on: crate::engines::DeviceKind) -> Arc<Trail> {
        let (mut kept, file) = crate::kept::File::<Lines>::at(file, TRAIL_WHAT, TRAIL_LOST);
        // the trail is for him to read on the connection screen: one that could not be read says so there
        if let Some(told) = file.opened.as_ref().map(|d| d.told(on)) {
            kept.lines.push_back(Line::Remark { at: now_ms(), what: told });
        }
        Arc::new(Trail { lines: Mutex::new(kept), file, latest: Mutex::default(), on })
    }

    /// Write a step down: in `steps` for whoever is following this one request, and in the trail itself when
    /// it failed, when it carried something he said, or when it is the first to work after a failure.
    pub(super) fn note(&self, steps: &mut Vec<Step>, ordered: bool, began: std::time::Instant, what: &str, way: Way, outcome: Result<u16, LinkError>) {
        let step = Step { at: now_ms(), what: what.to_string(), way, outcome, ms: began.elapsed().as_millis() as u64 };
        let recovered = step.outcome.is_ok() && self.last_by(way).is_some_and(|s| s.outcome.is_err());
        if step.outcome.is_err() || ordered || recovered {
            self.keep(Line::Step(step.clone()));
        }
        self.latest.lock().unwrap().insert(way, step.clone());
        steps.push(step);
    }

    /// Add a line to the trail, and to its file: written once the trail's lock is let go, so a request never
    /// waits on the disk to read how the last one went.
    pub(super) fn keep(&self, line: Line) {
        let save = {
            let mut trail = self.lines.lock().unwrap();
            // a file that could not be read when the app opened: once it can be, its lines come first
            self.file.again(&mut trail);
            trail.lines.push_back(line);
            while trail.lines.len() > TRAIL {
                trail.lines.pop_front();
            }
            self.file.save(&trail)
        };
        // the record is for him to read: one that could not be kept says so in itself, the first time in a row
        if let Some(told) = save.write(self.on) {
            self.lines.lock().unwrap().lines.push_back(Line::Remark { at: now_ms(), what: told });
        }
    }

    /// How the last try this way went since the app opened, whether it worked or not.
    pub(super) fn latest(&self, way: Way) -> Option<Step> {
        self.latest.lock().unwrap().get(&way).cloned()
    }

    /// How the last try each way went, as the trail has it.
    pub(super) fn last_by(&self, way: Way) -> Option<Step> {
        self.lines.lock().unwrap().lines.iter().rev().find_map(|l| match l {
            Line::Step(s) if s.way == way => Some(s.clone()),
            _ => None,
        })
    }
}

impl crate::kept::Rejoin for Lines {
    /// The file's lines first, then the ones written since.
    fn rejoin(&mut self, since: Self) {
        self.lines.extend(since.lines);
    }
}

/// One try at one request, one way: what the trail is made of. Nothing of what was said is in it, only the
/// kind of request, the way it went and how it ended. It never leaves the phone.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Step {
    pub(crate) at: u64,
    /// The method and the route, without anything after a `?`.
    pub(crate) what: String,
    pub(crate) way: Way,
    /// The status that came back, or what went wrong.
    pub(crate) outcome: Result<u16, LinkError>,
    pub(crate) ms: u64,
}

impl Step {
    /// One line of the diagnostics he can copy.
    pub(crate) fn line(&self) -> String {
        let way = match self.way {
            Way::Relay => "relay",
            Way::Near => "own network",
            Way::Kept => "kept at relay",
            Way::Paired => "direct",
        };
        let outcome = match &self.outcome {
            Ok(status) => format!("answered {status}"),
            Err(e) => e.told(),
        };
        format!("{} {} by {way}: {outcome} ({} ms)", clock(self.at), self.what, self.ms)
    }
}

/// One line of the trail: a step, or something worth a word that is not one.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) enum Line {
    Step(Step),
    Remark { at: u64, what: String },
}

impl Line {
    pub(super) fn told(&self) -> String {
        match self {
            Line::Step(step) => step.line(),
            Line::Remark { at, what } => format!("{} {what}", clock(*at)),
        }
    }
}

/// A time of day, for a line of the trail.
pub(super) fn clock(at: u64) -> String {
    let s = at / 1000;
    format!("{:02}:{:02}:{:02}Z", s / 3600 % 24, s / 60 % 60, s % 60)
}

/// What the trail's file holds, for him when it could not be read.
pub(super) const TRAIL_WHAT: &str = "The record of earlier requests";
/// What a save of the trail that failed costs him.
pub(super) const TRAIL_LOST: &str = "The lines after this are lost when the app closes.";

/// How many lines the link remembers, for the diagnostics.
pub(super) const TRAIL: usize = 300;
