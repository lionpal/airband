//! What his Settings and the first run show, as part of [`Desk::view`]: each job with what can be chosen for it,
//! his coding tools, how his summaries are written, and which step of the first run he is on. Worked out only
//! while one of those screens is open ([`Desk::settings_open`]): it asks the host for the keys it keeps.
//!
//! While something is being fetched or got ready, the desk watches how far it has got and tells the host each
//! time that changes ([`watch_work`]): a screen never asks again on a timer of its own.
use super::*;
use crate::choices::{Choice, ContactFrom, ContactNote, ContactWays, DownloadAsk, SummaryTool};

/// How long a newer catalogue is not asked for again once it has been: opening Settings again a moment later
/// asks nothing.
const CATALOGUE_AGAIN: Duration = Duration::from_secs(300);
/// How often what is being fetched or got ready is looked at while it is under way.
const WORK_LOOK: Duration = Duration::from_millis(250);

/// One job he chooses something for, as Settings and the first run show it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskJob {
    pub job: ChoiceJob,
    /// Everything he can choose for it, in the order to show it, each with how it stands.
    pub choices: Vec<Choice>,
    /// What is chosen for it, in a few words, for its row in Settings.
    pub chosen: String,
    /// A text to the person who makes airband, for the end of its list. Nothing when this build names no one.
    pub contact: Option<ContactNote>,
}

/// What his Settings and the first run show.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskSettings {
    /// Each job, in the order the first run asks about them.
    pub jobs: Vec<DeskJob>,
    /// Every coding tool airband works with, in the order to show them.
    pub coding_tools: Vec<crate::services::CodingTool>,
    /// The ones he uses, by id.
    pub tools: Vec<String>,
    /// Whose sign-in writes his summaries, and whether he is to be asked which.
    pub summary_tool: SummaryTool,
    /// A text to the person who makes airband, for the end of the list of coding tools.
    pub tools_contact: Option<ContactNote>,
    /// The ways to write to him from Settings, under Support: a text, and WhatsApp where he has it.
    pub contact: Option<ContactWays>,
    /// What the first run asks once before it downloads anything: the models chosen for this phone that are not
    /// on it. Nothing when there are none.
    pub downloads: Option<DownloadAsk>,
    /// How his summaries are to be written, the whole text.
    pub brief: String,
    /// Agents on his computers can message each other: experimental, off until he turns it on.
    pub peers: bool,
    /// Agents can start agents on his other computers without asking him first: experimental, off until he turns
    /// it on, and shown only while the one above is on.
    pub peers_start: bool,
    /// His computers can take sessions from each other (`airband move`), which ends them where they were:
    /// experimental, off until he turns it on, and shown only while messages between computers are on.
    pub peers_move: bool,
    /// Every request for leave is allowed by itself, on all his computers: experimental, off until he turns it
    /// on.
    pub approve_all: bool,
    /// Every question an agent asks him is left to that agent, on all his computers: experimental, off until he
    /// turns it on.
    pub your_call_all: bool,
    /// Switch to another saved account and resume held agents when a usage limit is hit, on all his computers:
    /// experimental, off until he turns it on.
    pub auto_switch_accounts: bool,
    /// The first run, while he is going through it.
    pub first_run: Option<FirstRun>,
}

/// One screen of the first run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FirstRunPage {
    /// The coding agent he uses most.
    Tools,
    /// What does one job.
    Job { job: ChoiceJob },
    /// Putting airband on his computer and pairing the two.
    Computer,
}

/// What the main button of a first-run screen does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FirstRunGo {
    /// On to the next screen, or done.
    Continue,
    /// Scan the code his computer shows.
    Scan,
}

/// What the last first-run screen tells him to run on his computer, tailored to the coding agent he chose.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ComputerSetup {
    /// Lead-in line above the command card: names the coding agent he chose, or "your agents" when none.
    pub open: String,
    /// Primary install command (Mac & Linux on phones and Macs; Windows PowerShell on PCs).
    pub command: String,
    /// Label above the primary command ("Mac or Linux" / "Windows (PowerShell)").
    pub command_label: String,
    /// Alternate OS command (Windows PowerShell on phones and Macs; Mac & Linux on PCs).
    pub alt_command: String,
    /// Label above the alternate command.
    pub alt_command_label: String,
    /// What happens after running the command.
    pub then: String,
    /// One short reminder for the coding agent he chose on screen 1, if any.
    pub tool_note: Option<String>,
}

/// Where he is in the first run.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FirstRun {
    /// The screen he is on, counted from 0.
    pub at: u32,
    /// How many screens there are: the computer's is left out for someone paired already.
    pub steps: u32,
    pub page: FirstRunPage,
    /// What the main button does, and whether it can be pressed yet: the first screen waits for him to pick a
    /// coding agent, and none is picked for him.
    pub go: FirstRunGo,
    pub can_go: bool,
    /// There is a screen to go back to.
    pub back: bool,
    /// A pairing link can be pasted here.
    pub paste: bool,
    /// He is paired on the computer's screen, by the scan, a link or the demo: the first run is over.
    pub done: bool,
    /// What the last screen tells him to run on his computer.
    pub computer: ComputerSetup,
}

/// What the main button of the first run did ([`Desk::first_run_go`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FirstRunNext {
    /// On to the next screen.
    Moved,
    /// The first run is over: fetch what he chose and close.
    Finish,
    /// Open the scanner.
    Scan,
    /// Nothing: it cannot be pressed yet, or no first run is open.
    Nothing,
}

/// Which screen of the first run he is on, and whether this device was added by another of his.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FirstRunAt(u32, bool);

/// What a device added by another of his still has to choose: what listens and what speaks are its own; the
/// rest is his computers', chosen already.
const OWN_JOBS: [ChoiceJob; 2] = [ChoiceJob::Ears, ChoiceJob::Voice];

const MAC_LINUX_INSTALL: &str = "curl -fsSL https://airband.dev/install.sh | sh";
const WINDOWS_INSTALL: &str = "irm https://airband.dev/install.ps1 | iex";

/// What the last first-run screen tells him to run on his computer, given this device and the coding tool he chose.
fn computer_setup(kind: DeviceKind, tools: &[String], coding_tools: &[crate::services::CodingTool]) -> ComputerSetup {
    let chosen = tools.first().and_then(|id| coding_tools.iter().find(|t| t.id == *id));
    let open = match chosen {
        Some(tool) => format!("On the computer where you use {}, run this in a terminal:", tool.name),
        None => "On the computer where your agents work, run this in a terminal:".into(),
    };
    let (command_label, command, alt_command_label, alt_command) = match kind {
        DeviceKind::Pc => ("Windows (PowerShell)", WINDOWS_INSTALL, "Mac or Linux", MAC_LINUX_INSTALL),
        DeviceKind::Phone | DeviceKind::Mac => ("Mac or Linux", MAC_LINUX_INSTALL, "Windows (PowerShell)", WINDOWS_INSTALL),
    };
    let then = match kind {
        DeviceKind::Phone => "It installs airband, starts it, and shows a code to scan. More at airband.dev.",
        DeviceKind::Mac | DeviceKind::Pc => "It installs airband, starts it, and prints a link to paste here. More at airband.dev.",
    };
    let tool_note = chosen.map(|t| t.first.trim()).filter(|s| !s.is_empty()).map(str::to_string);
    ComputerSetup {
        open,
        command: command.into(),
        command_label: command_label.into(),
        alt_command: alt_command.into(),
        alt_command_label: alt_command_label.into(),
        then: then.into(),
        tool_note,
    }
}

impl FirstRunAt {
    /// The first run's screens, for this many jobs, paired or not, with these coding tools chosen.
    fn shown(self, jobs: &[ChoiceJob], paired: bool, tools: bool, computer: ComputerSetup) -> FirstRun {
        let at = self.0;
        // added by another of his devices: only this device's own choices, and the last of them finishes
        if self.1 {
            let at = at.min(OWN_JOBS.len() as u32 - 1);
            return FirstRun { at, steps: OWN_JOBS.len() as u32, page: FirstRunPage::Job { job: OWN_JOBS[at as usize] }, go: FirstRunGo::Continue, can_go: true, back: at > 0, paste: false, done: false, computer };
        }
        // screen 0 asks which coding agent he uses so summaries default to its sign-in and the last screen shows
        // the right setup note and install command
        let last = jobs.len() as u32 + 1;
        let page = match at {
            0 => FirstRunPage::Tools,
            n if n <= jobs.len() as u32 => FirstRunPage::Job { job: jobs[n as usize - 1] },
            _ => FirstRunPage::Computer,
        };
        FirstRun {
            at,
            // someone paired already is only shown the choices: no computer's screen
            steps: if paired && at < last { last } else { last + 1 },
            page,
            go: if at >= last { FirstRunGo::Scan } else { FirstRunGo::Continue },
            can_go: at != 0 || tools,
            back: at > 0,
            paste: at >= last,
            done: paired && at >= last,
            computer,
        }
    }
}

#[uniffi::export]
impl Desk {
    /// One of the screens that choose things (Settings, the first run) is open, or all are closed: while one is,
    /// [`DeskView::settings`] says what they show, and a newer catalogue of what can be chosen is asked for.
    pub fn settings_open(&self, open: bool) {
        let ask = {
            let mut state = self.shared.state.lock().unwrap();
            state.settings = open;
            let due = open && state.catalogue_asked.is_none_or(|at| at.elapsed() > CATALOGUE_AGAIN);
            if due {
                state.catalogue_asked = Some(std::time::Instant::now());
            }
            due && !self.data_dir.is_empty()
        };
        self.shared.host.changed();
        if ask {
            let (dir, shared) = (self.data_dir.clone(), Arc::downgrade(&self.shared));
            thread::spawn(move || {
                if crate::catalog::refresh_catalog(dir)
                    && let Some(shared) = shared.upgrade()
                {
                    shared.host.changed();
                }
            });
        }
    }

    /// The first run begins, at this screen (0 for the first). [`DeskSettings::first_run`] says where he is.
    pub fn first_run_open(&self, at: u32) {
        self.shared.state.lock().unwrap().first_run = Some(FirstRunAt(at, false));
        self.settings_open(true);
    }

    /// This device was added from the first run by another of his devices: the first run goes on with only what
    /// is this device's own to choose, what listens and what speaks, and the last of those finishes it.
    pub fn first_run_joined(&self) {
        if let Some(at) = self.shared.state.lock().unwrap().first_run.as_mut() {
            *at = FirstRunAt(0, true);
        }
        self.shared.host.changed();
    }

    /// The main button of the first run: on to the next screen, the end, or the scanner.
    pub fn first_run_go(&self) -> FirstRunNext {
        let jobs = self.choice_jobs();
        let tools = !self.shared.chooser.tools().is_empty();
        let computer = computer_setup(self.shared.chooser.kind(), &[], &[]);
        let next = {
            let mut state = self.shared.state.lock().unwrap();
            let paired = !state.computers.is_empty();
            let Some(at) = state.first_run.as_mut() else { return FirstRunNext::Nothing };
            let last = jobs.len() as u32 + 1;
            match at.shown(&jobs, paired, tools, computer) {
                FirstRun { can_go: false, .. } => return FirstRunNext::Nothing,
                // added by another of his devices: the last of its own choices finishes it
                FirstRun { at: n, steps, .. } if at.1 && n + 1 >= steps => FirstRunNext::Finish,
                FirstRun { .. } if at.1 => {
                    at.0 += 1;
                    FirstRunNext::Moved
                }
                // the last of the choices, for someone paired already: done
                FirstRun { at: n, .. } if n + 1 == last && paired => FirstRunNext::Finish,
                FirstRun { at: n, .. } if n < last => {
                    at.0 += 1;
                    FirstRunNext::Moved
                }
                _ => FirstRunNext::Scan,
            }
        };
        self.shared.host.changed();
        next
    }

    /// Back a screen in the first run.
    pub fn first_run_back(&self) {
        if let Some(at) = self.shared.state.lock().unwrap().first_run.as_mut() {
            at.0 = at.0.saturating_sub(1);
        }
        self.shared.host.changed();
    }

    /// The first run is over.
    pub fn first_run_close(&self) {
        self.shared.state.lock().unwrap().first_run = None;
        self.settings_open(false);
    }
}

impl Desk {
    /// What Settings and the first run show, while one of them is open. Takes the state's lock in turn: the
    /// choices ask the host for its keys, which is never done holding it.
    pub(super) fn settings_shown(&self) -> Option<DeskSettings> {
        let (open, paired, first_run) = {
            let state = self.shared.state.lock().unwrap();
            (state.settings, !state.computers.is_empty(), state.first_run)
        };
        if !open {
            return None;
        }
        let jobs: Vec<ChoiceJob> = self.choice_jobs();
        let coding_tools = crate::services::coding_tools();
        let tools = self.tools();
        let computer = computer_setup(self.shared.chooser.kind(), &tools, &coding_tools);
        Some(DeskSettings {
            first_run: first_run.map(|at| at.shown(&jobs, paired, !tools.is_empty(), computer)),
            jobs: jobs.into_iter().map(|job| DeskJob { job, chosen: self.chosen_label(job), choices: self.choices(job), contact: crate::choices::contact_note(ContactFrom::Job { job }) }).collect(),
            coding_tools,
            tools,
            summary_tool: self.summary_tool(),
            tools_contact: crate::choices::contact_note(ContactFrom::Tools),
            contact: crate::choices::contact_ways(),
            downloads: self.downloads_wanted(),
            brief: self.summary_brief(),
            peers: self.peers_on(),
            peers_start: self.peers_start_on(),
            peers_move: self.peers_move_on(),
            approve_all: self.approve_all_on(),
            your_call_all: self.your_call_all_on(),
            auto_switch_accounts: self.auto_switch_accounts_on(),
        })
    }
}

/// How far what is being done for each job has got, as the screens show it: what changes on its own while a
/// download or getting a model ready goes on.
fn work_now(chooser: &crate::choices::Chooser) -> Option<Vec<crate::choices::Progress>> {
    let jobs = [ChoiceJob::Reads, ChoiceJob::Ears, ChoiceJob::Voice];
    let now: Vec<_> = jobs.iter().map(|job| chooser.progress(*job)).collect();
    now.iter().any(|(work, _)| work.is_some()).then_some(now)
}

/// While anything is being fetched or got ready, look at how far it has got a few times a second and tell the
/// host when that has changed, and once more when it is over. Nothing is looked at while nothing is under way.
/// Ends with the desk.
pub(super) fn watch_work(shared: std::sync::Weak<Shared>) {
    thread::spawn(move || {
        let mut last = None;
        loop {
            let Some(held) = shared.upgrade() else { return };
            let waiter = held.chooser.work_begun();
            let seen = waiter.seen();
            let now = work_now(&held.chooser);
            if now != last {
                held.host.changed();
                last = now;
            }
            let busy = last.is_some();
            drop(held);
            if busy {
                thread::sleep(WORK_LOOK);
            } else {
                // until something is set going, or a while, so a desk let go ends this
                waiter.wait_past(seen, Duration::from_secs(2));
            }
        }
    });
}
