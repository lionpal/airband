//! The demo in his list of computers: a pretend computer ([`crate::demo`]) in place of any of his own, so
//! someone with none can try the app. It is there from when he asks for it until he leaves it or pairs a
//! computer, across launches; its chat starts over with each.
use super::*;
use crate::demo::DemoTower;

/// What `demo.json` holds (`airband.kept.demo/1`; version 0, from before versions, has the same shape).
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Trying {
    on: bool,
}
impl airband_core::schema::Versioned for Trying {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.demo", oldest: 0, newest: 1 };
}
impl airband_io::kept::Keepable for Trying {}

impl crate::kept::Rejoin for Trying {
    fn rejoin(&mut self, since: Trying) {
        self.on |= since.on;
    }
}

/// Whether he is trying the demo, as this device keeps it.
#[derive(Default)]
pub(super) struct KeptDemo {
    now: Trying,
    keeper: airband_io::kept::Keeper,
    /// What he is to be told about the file when the desk opens: it could not be read.
    pub(super) opened: Option<String>,
}

impl KeptDemo {
    pub(super) fn open(dir: &str) -> KeptDemo {
        let (now, keeper, opened) = crate::kept::open(crate::kept::file(dir, "demo.json"), "Whether the demo is open");
        KeptDemo { now, keeper, opened }
    }
    /// The words to tell him when it could not be kept.
    #[must_use]
    fn set(&mut self, on: bool) -> Option<String> {
        crate::kept::again(&self.keeper, &mut self.now);
        if self.now.on == on {
            return None;
        }
        self.now.on = on;
        crate::kept::told(self.keeper.save(&self.now), "Whether the demo is open is not kept if the app closes.")
    }
}

#[uniffi::export]
impl Desk {
    /// Try the app with a pretend computer ([`DeskView::demo`]). Nothing happens when a computer is paired.
    pub fn open_demo(&self) {
        let lost = {
            let mut state = self.shared.state.lock().unwrap();
            if state.computers.is_empty() { state.demo.set(true) } else { None }
        };
        if let Some(lost) = lost {
            self.shared.host.note(lost);
        }
        self.resume_demo();
        self.shared.host.changed();
    }

    /// Done with the demo: its computer goes, with everything said on it.
    pub fn leave_demo(&self) {
        let gone: Vec<Computer> = {
            let mut state = self.shared.state.lock().unwrap();
            let (gone, kept) = std::mem::take(&mut state.computers).into_iter().partition(Computer::is_demo);
            state.computers = kept;
            gone
        };
        self.demo_over(gone.first());
        self.shared.moved.notify_all();
        gone.iter().for_each(|s| s.radio.stop());
        self.shared.host.changed();
    }
}

impl Desk {
    /// The demo's computer is put in his list when he is trying it and no computer is there.
    pub(super) fn resume_demo(&self) {
        let (calling, epoch) = {
            let mut state = self.shared.state.lock().unwrap();
            if !state.demo.now.on || !state.computers.is_empty() {
                return;
            }
            state.epochs += 1;
            (state.calling, state.epochs)
        };
        let tower = DemoTower::open();
        let name = tower.name().to_string();
        let origin = Origin::Demo(tower);
        let Ok(radio) = self.connect(&origin, None) else { return };
        radio.set_call_mode(calling);
        let computer = Computer::new(origin, epoch, radio.clone(), name, String::new());
        let id = computer.id();
        {
            let mut state = self.shared.state.lock().unwrap();
            // a computer paired, or the demo left, meanwhile
            if !state.demo.now.on || !state.computers.is_empty() {
                radio.stop();
                return;
            }
            state.computers.push(computer);
        }
        let shared = self.shared.clone();
        thread::spawn(move || follow(shared, radio, id, epoch));
    }

    /// The demo is over: what this device kept of it goes, and `demo`, its computer when it was open, answers
    /// nothing more. Whoever took it from the list stops its radio.
    pub(super) fn demo_over(&self, demo: Option<&Computer>) {
        let lost: Vec<String> = {
            let mut state = self.shared.state.lock().unwrap();
            let kept = state.demo.set(false);
            let forgotten = demo.map(|demo| forget(&mut state, demo));
            kept.into_iter().chain(forgotten.into_iter().flatten()).collect()
        };
        if let Some(Computer { origin: Origin::Demo(tower), .. }) = demo {
            tower.leave();
        }
        self.shared.floor.clear_for(&demo.iter().map(|d| d.id()).collect::<Vec<_>>());
        lost.into_iter().for_each(|lost| self.shared.host.note(lost));
    }
}

/// Nothing of the demo's is left among what is kept about his computers. The words to tell him when that could
/// not be kept.
fn forget(state: &mut State, demo: &Computer) -> Vec<String> {
    let id = demo.id();
    let ours = |agent: &str| demo.agents.iter().any(|a| a.id == agent);
    state.focus = Focus::default();
    state.slash = slash::Slash::default();
    state.answered.retain(|m| !demo.messages.iter().any(|d| d.id == *m));
    if state.asking.as_ref().is_some_and(|a| a.at == id) {
        state.asking = None;
    }
    state.uploads.retain(|u| {
        if u.station == id {
            u.dropped.store(true, Ordering::SeqCst);
        }
        u.station != id
    });
    let marks = &mut state.read.marks;
    let had = marks.upto.len() + marks.pictures.len();
    marks.upto.retain(|agent, _| !ours(agent));
    marks.pictures.remove(id.as_str());
    let read = if marks.upto.len() + marks.pictures.len() < had { state.read.keep() } else { None };
    let rooms: HashSet<String> = demo.agents.iter().map(|a| a.room.clone()).collect();
    read.into_iter().chain(state.colours.let_go(&rooms)).collect()
}
