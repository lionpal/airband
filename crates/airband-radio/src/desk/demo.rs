//! The demo in his list of computers: a pretend computer ([`crate::demo`]) in place of any of his own, so
//! someone with none can try the app. It is there from when he asks for it until he leaves it or pairs a
//! computer, across launches; its chat starts over with each.
use super::*;
use crate::demo::DemoTower;

/// What `demo.json` holds (`airband.kept.demo/1`; version 0, from before versions, has the same shape).
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Trying {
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
    /// `demo.json`. Its `opened` is what he is to be told about it when the desk opens: it could not be read.
    pub(super) file: crate::kept::File<Trying>,
}

/// What this file holds, for him when it could not be read.
pub(crate) const DEMO_WHAT: &str = "Whether the demo is open";
impl KeptDemo {
    pub(super) fn open(dir: &str) -> KeptDemo {
        let (now, file) = crate::kept::File::open(dir, "demo.json", DEMO_WHAT, "Whether the demo is open is not kept if the app closes.");
        KeptDemo { now, file }
    }
    /// Whether he is trying it now.
    pub(super) fn on(&self) -> bool {
        self.now.on
    }
    /// The save, when it changed.
    fn set(&mut self, on: bool) -> Option<crate::kept::Save> {
        self.file.again(&mut self.now);
        if self.now.on == on {
            return None;
        }
        self.now.on = on;
        Some(self.file.save(&self.now))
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
        if let Some(lost) = lost.and_then(|s| s.write(self.shared.chooser.kind())) {
            self.shared.host.note(lost, NoteLevel::Error);
        }
        self.resume_demo();
        self.shared.host.changed();
    }

    /// The demo with no agents and nothing said: for development builds and UI tests, to show what a paired
    /// computer with no agents looks like ([`DeskView::no_agents`]). As [`Desk::open_demo`] otherwise; it lasts
    /// until the app closes. A demo open already, with its agents, is left first.
    pub fn open_empty_demo(&self) {
        if self.shared.state.lock().unwrap().computers.iter().any(Computer::is_demo) {
            self.leave_demo();
        }
        self.shared.state.lock().unwrap().demo_empty = true;
        self.open_demo();
    }

    /// For development builds and UI tests: the demo lists pretend clients in Settings, Clients, and, for a
    /// `stage` (`joiner-showing`, `joiner-asking`, `joiner-checking`, `inviter-showing`, `inviter-asking`), shows a
    /// pretend adding of a device at that stage, with the words of a real one and no meeting. Opens the demo first;
    /// nothing happens when one of his computers is paired.
    pub fn demo_join(&self, stage: String) {
        if self.shared.state.lock().unwrap().computers.iter().any(|c| !c.is_demo()) {
            return;
        }
        self.open_demo();
        self.shared.demo_clients.lock().unwrap().get_or_insert_with(Vec::new);
        self.demo_joining(&stage);
        self.shared.host.changed();
    }

    /// For development builds and UI tests: the new device comes to the demo's pretend invitation
    /// (`inviter-showing`), wherever he is, as a real one would.
    pub fn demo_join_arrives(&self) {
        self.demo_arrives();
    }

    /// Done with the demo: its computer goes, with everything said on it.
    pub fn leave_demo(&self) {
        let gone: Vec<Computer> = {
            let mut state = self.shared.state.lock().unwrap();
            state.changed();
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
        let (calling, epoch, empty) = {
            let mut state = self.shared.state.lock().unwrap();
            if !state.demo.on() || !state.computers.is_empty() {
                return;
            }
            state.epochs += 1;
            (state.calling, state.epochs, state.demo_empty)
        };
        let tower = if empty { DemoTower::open_empty() } else { DemoTower::open() };
        let name = tower.name().to_string();
        let origin = Origin::Demo(tower);
        let Ok(radio) = self.connect(&origin, None) else { return };
        radio.set_call_mode(calling);
        let computer = Computer::new(origin, epoch, radio.clone(), name, String::new());
        let id = computer.id();
        {
            let mut state = self.shared.state.lock().unwrap();
            // a computer paired, or the demo left, meanwhile
            if !state.demo.on() || !state.computers.is_empty() {
                radio.stop();
                return;
            }
            state.changed();
            state.computers.push(computer);
        }
        let shared = self.shared.clone();
        thread::spawn(move || follow(shared, radio, id, epoch));
    }

    /// The demo is over: what this device kept of it goes, and `demo`, its computer when it was open, answers
    /// nothing more. Whoever took it from the list stops its radio.
    pub(super) fn demo_over(&self, demo: Option<&Computer>) {
        let saves: Vec<crate::kept::Save> = {
            let mut state = self.shared.state.lock().unwrap();
            let kept = state.demo.set(false);
            let forgotten = demo.map(|demo| forget(&mut state, demo));
            kept.into_iter().chain(forgotten.into_iter().flatten()).collect()
        };
        let lost: Vec<String> = saves.into_iter().filter_map(|s| s.write(self.shared.chooser.kind())).collect();
        if let Some(Computer { origin: Origin::Demo(tower), .. }) = demo {
            tower.leave();
        }
        self.shared.floor.clear_for(&demo.iter().map(|d| d.id()).collect::<Vec<_>>());
        lost.into_iter().for_each(|lost| self.shared.host.note(lost, NoteLevel::Error));
    }
}

/// Nothing of the demo's is left among what is kept about his computers. The saves, to write once the lock is
/// let go.
fn forget(state: &mut State, demo: &Computer) -> Vec<crate::kept::Save> {
    let id = demo.id();
    let ours = |agent: &str| demo.agents.iter().any(|a| a.id == agent);
    state.focus = Focus::default();
    let commands = state.slash.forget(&demo.agents.iter().map(|a| a.id.clone()).collect());
    state.answered.retain(|m| !demo.messages.iter().any(|d| d.id == *m));
    if state.asking.as_ref().is_some_and(|a| a.at == id) {
        state.asking = None;
    }
    state.uploads_mut().retain(|u| {
        if u.station == id {
            u.dropped.store(true, Ordering::SeqCst);
        }
        u.station != id
    });
    let marks = &mut state.read.marks;
    let had = marks.upto.len() + marks.pictures.len();
    marks.upto.retain(|agent, _| !ours(agent));
    marks.pictures.remove(id.as_str());
    let read = (marks.upto.len() + marks.pictures.len() < had).then(|| state.read.keep());
    let rooms: HashSet<String> = demo.agents.iter().map(|a| a.room.clone()).collect();
    state.changed();
    read.into_iter().chain(state.colours.let_go(&rooms)).chain(commands).collect()
}
