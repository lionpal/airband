//! What the car's screen shows, decided here and only drawn by the host: his agents, most recently active first;
//! his teams; his computers; one agent with its latest lines and what he can do about them; and the voice
//! screen's words and buttons.
//!
//! Apple's rules for an app whose main way in is the voice shape it. The voice screen comes up first. At
//! most three screens are up at once, the first one counted ([`CAR_DEPTH`]): the tabs, one agent pushed on
//! them, and the voice screen over either. Nothing is typed, and no line is long.
use super::*;

/// The most screens the car may show at once, the first one counted: Apple's limit for this kind of app.
pub const CAR_DEPTH: u32 = 3;
/// How many of an agent's latest lines its screen shows.
const LATEST: usize = 3;
/// How long a line on the car's screen may be, in characters.
const LINE: usize = 80;

/// A screen the car can show. The tabs are the first; an agent is pushed on them; the voice screen, or an
/// alert in its place, is put over whichever is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CarScreen {
    Tabs,
    Agent,
    Voice,
    /// What could not be done, said with one button: put up where the voice screen would have been.
    Alert,
}

/// Whether the car may show these screens, first to last: the tabs first and only first, then an agent at
/// most once, then the voice screen or an alert at most once and last; no more than [`CAR_DEPTH`] in all.
#[uniffi::export]
pub fn car_fits(screens: Vec<CarScreen>) -> bool {
    use CarScreen::*;
    let over = |s: &CarScreen| matches!(s, Voice | Alert);
    let shape = match screens.as_slice() {
        [Tabs] | [Tabs, Agent] => true,
        [Tabs, last] | [Tabs, Agent, last] => over(last),
        _ => false,
    };
    shape && screens.len() as u32 <= CAR_DEPTH
}

/// What a row or a button on the car does.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum CarAct {
    /// Show this agent's screen.
    Open { agent: String },
    /// Put the voice screen up with the conversation on: for this agent when one is named, for everyone
    /// otherwise; what he says answers `re` when it is set. With `listen`, the microphone opens at once.
    Talk { agent: Option<String>, re: Option<String>, listen: bool },
    /// Put the voice screen up and read this message aloud: who said it, its short form, and the answers it offers.
    Read { agent: String, message: String },
    /// Answer this question with one of the answers it offers.
    Tap { message: String, tapped: Tapped },
}

impl CarAct {
    /// The screen it puts up, if any.
    pub(crate) fn opens(&self) -> Option<CarScreen> {
        match self {
            CarAct::Open { .. } => Some(CarScreen::Agent),
            CarAct::Talk { .. } | CarAct::Read { .. } => Some(CarScreen::Voice),
            CarAct::Tap { .. } => None,
        }
    }
}

/// The screen an act puts up, if any: what a host checks with [`car_fits`] before it shows it.
#[uniffi::export]
pub fn car_opens(act: CarAct) -> Option<CarScreen> {
    act.opens()
}

/// What a tap does while the voice screen is up over the lists (an overlay, where the car can show one):
/// picking an agent is talking with it from now on, the microphone as it is and what he is saying going to it
/// ([`Desk::address`]), in place of opening its screen. Any other tap does what it does.
#[uniffi::export]
pub fn car_under_voice(act: CarAct) -> CarAct {
    match act {
        CarAct::Open { agent } => CarAct::Talk { agent: Some(agent), re: None, listen: false },
        other => other,
    }
}

/// The picture beside a row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum CarPicture {
    /// An agent's two characters on its team's colour, as the phone draws them.
    Badge { badge: String, colour: Option<u8> },
    /// A computer, drawn as it is on the phone.
    Computer { picture: ComputerPicture },
    /// A mark from the platform's symbol set, by its name.
    Symbol { name: String },
}

/// One row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CarRow {
    pub text: String,
    /// A second line, only where the driver needs it.
    pub detail: Option<String>,
    pub picture: Option<CarPicture>,
    /// What a tap does; nothing for a row that only says something.
    pub act: Option<CarAct>,
}

/// Rows under one heading, or none.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CarSection {
    pub header: Option<String>,
    pub rows: Vec<CarRow>,
}

/// Which tab it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CarTabKind {
    Agents,
    Teams,
    Computers,
}

/// One tab of the first screen.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CarTab {
    pub kind: CarTabKind,
    pub title: String,
    /// Its mark, in the platform's symbol set.
    pub symbol: String,
    /// Something in it is waiting on him: the tab carries the small red mark.
    pub needs_you: bool,
    pub sections: Vec<CarSection>,
}

/// One agent's screen: what it asks, what he can do, and its latest lines.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CarAgent {
    pub id: String,
    pub title: String,
    pub sections: Vec<CarSection>,
}

/// A state of the voice screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CarVoiceKind {
    Ready,
    Listening,
    Sending,
    Speaking,
    Offline,
}

/// What a button on the voice screen does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CarVoiceAction {
    /// The talk button: the first press opens the microphone and the second sends.
    Talk,
    /// Take back what he is saying.
    Cancel,
    /// Stop what is being read.
    Quiet,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CarVoiceButton {
    pub action: CarVoiceAction,
    pub title: String,
    pub symbol: String,
}

/// One state of the voice screen: its words, longest first (the car shows the longest that fits), its mark,
/// and its buttons, two at most.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CarVoiceState {
    pub kind: CarVoiceKind,
    pub titles: Vec<String>,
    pub symbol: String,
    /// Show the badge of the agent he is talking with in place of the mark.
    pub badge: bool,
    pub buttons: Vec<CarVoiceButton>,
}

/// An agent as the voice screen shows it: its badge on its team's colour, as the phone shows it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CarFace {
    pub agent: String,
    pub callsign: String,
    pub badge: String,
    pub colour: Option<u8>,
    pub working: bool,
}

/// The voice screen for the conversation that is on: with one agent, or with everyone.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CarVoice {
    /// The agents he is talking with (the one, its team, or everyone), those working first: the picture the
    /// screen shows while it waits. No more than [`CAR_FACES`].
    pub faces: Vec<CarFace>,
    /// Who of them is working, in a few words for the top of the screen ("Tama is working…", "6 agents are working…"), which
    /// can change while the screen is up. Empty when nobody is.
    pub busy: String,
    /// The agent he is talking with, by id, when it is one.
    pub agent: Option<String>,
    /// What that agent is called; empty with everyone.
    pub with: String,
    pub states: Vec<CarVoiceState>,
    /// The words on the button that ends the conversation.
    pub end: String,
    /// The top of the screen while nobody is speaking: who is working, or else who he is talking with.
    pub top: String,
    /// The badges beside it: those working, or else the agent he is talking with.
    pub top_faces: Vec<CarFace>,
    /// What the car says when the microphone may not be used, longest first: it can be allowed only on the
    /// phone, which he is not asked to touch.
    pub no_mic: Vec<String>,
}

/// How much the car can show, as it says: rows in a list, sections in a list, and tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct CarRoom {
    pub rows: u32,
    pub sections: u32,
    pub tabs: u32,
}

/// Everything the car's screens show.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CarView {
    /// The displayed page of the Agents list (zero based), and how many pages fit this car.
    pub agent_page: u32,
    pub agent_pages: u32,
    pub paired: bool,
    /// What happens when the car connects: the voice screen, ready to talk. Nothing while he is not paired.
    pub launch: Option<CarAct>,
    pub tabs: Vec<CarTab>,
    /// The agent asked for, while it is still there.
    pub agent: Option<CarAgent>,
    pub voice: CarVoice,
}

/// Who is working, in a few words: the one or two by name, more by how many, with the subagents they have
/// running after a plus ("airband+3 is working", "7+3 agents are working"). The phone's foot and the car's
/// voice screen both say it.
#[uniffi::export]
pub fn working_words(callsigns: Vec<String>, subagents: u32) -> String {
    let plus = if subagents > 0 { format!("+{subagents}") } else { String::new() };
    match callsigns.as_slice() {
        [] => String::new(),
        [one] => format!("{one}{plus} is working"),
        [one, two] if plus.is_empty() => format!("{one} and {two} are working"),
        all => format!("{}{plus} agents are working", all.len()),
    }
}

/// Count each working chat once. Managed workers and tool-reported subagents both go after
/// the plus. When only workers are busy, say so without suggesting the lead is working.
#[uniffi::export]
pub fn working_summary(workers: Vec<DeskWorker>) -> String {
    summary(&workers)
}

fn summary(workers: &[DeskWorker]) -> String {
    let mut parents = Vec::new();
    let mut helpers = 0u32;
    for w in workers {
        if !w.managed {
            parents.push(w.callsign.clone());
        }
        helpers = helpers.saturating_add(u32::from(w.managed)).saturating_add(w.subagents);
    }
    match (parents.is_empty(), helpers) {
        (true, 1) => "1 active worker".into(),
        (true, n) if n > 1 => format!("{n} active workers"),
        _ => working_words(parents, helpers),
    }
}

/// The voice screen state to show for where the conversation is.
#[uniffi::export]
pub fn car_voice_kind(status: RadioStatus, mic: MicState) -> CarVoiceKind {
    match (mic, status) {
        (MicState::Open | MicState::Reply, _) => CarVoiceKind::Listening,
        (MicState::Closing, _) | (_, RadioStatus::Sending) => CarVoiceKind::Sending,
        (_, RadioStatus::Offline) => CarVoiceKind::Offline,
        (_, RadioStatus::Speaking { .. }) => CarVoiceKind::Speaking,
        // Status can arrive from another computer or an already-ended turn. The same
        // capture state that drives the phone decides whether the car offers Send.
        (_, RadioStatus::Listening | RadioStatus::Idle) => CarVoiceKind::Ready,
    }
}

#[uniffi::export]
impl Desk {
    /// What the car shows, with `agent`'s screen when one is asked for, fitted to what the car can show.
    /// Changes nothing: nothing is marked read.
    pub fn car(&self, agent: Option<String>, room: CarRoom) -> CarView {
        self.car_page(agent, room, 0)
    }

    /// The same screens with the requested page of agents. A smaller roster clamps to its last page.
    pub fn car_page(&self, agent: Option<String>, room: CarRoom, page: u32) -> CarView {
        let mut view = self.view();
        let (said, computers, activity) = {
            let state = self.shared.state.lock().unwrap();
            let all = state.merged();
            // The phone nests workers under their lead. The car can address each of them in its one list.
            let everyone = state.everyone();
            let activity = everyone.iter().filter_map(|a| a.active_at.map(|at| (a.id.clone(), at))).collect();
            let workers: Vec<_> = everyone.into_iter().filter(|a| a.reports_to.is_some() && !a.archived && !a.hidden).collect();
            if !workers.is_empty() {
                let line_index = super::view::AgentLineIndex::build(&state, &all);
                for group in super::view::rooms(&state, &workers, &line_index, &HashMap::new(), &HashMap::new()) {
                    if let Some(room) = view.rooms.iter_mut().find(|r| r.id == group.id) {
                        room.members.extend(group.members);
                    } else {
                        view.rooms.push(group);
                    }
                }
            }
            let said: Vec<ChatMessage> = all.iter().map(|m| m.clone().opened(state.is_open(&m.id))).collect();
            let computers: Vec<(DeskComputer, bool)> = state.computers.iter().map(|c| (state.shown(c), c.online)).collect();
            (said, computers, activity)
        };
        car_view(&view, &said, &computers, agent.as_deref(), room, page, activity)
    }
}

/// The car's view, from the desk's view, every line said (oldest first), and each computer with whether it
/// can be reached.
pub(crate) fn car_view(view: &DeskView, said: &[ChatMessage], computers: &[(DeskComputer, bool)], agent: Option<&str>, room: CarRoom, page: u32, mut activity: HashMap<String, u64>) -> CarView {
    let voice = voice(view);
    if !view.paired {
        let row = CarRow { text: "Not paired with a computer yet".into(), detail: None, picture: None, act: None };
        let tab = CarTab { kind: CarTabKind::Agents, title: "Agents".into(), symbol: "person.2.fill".into(), needs_you: false, sections: vec![CarSection { header: None, rows: vec![row] }] };
        return CarView { agent_page: 0, agent_pages: 1, paired: false, launch: None, tabs: vec![tab], agent: None, voice };
    }
    for message in said {
        if let Some(id) = message.agent.as_deref().filter(|_| !message.his) {
            if let Some(at) = activity.get_mut(id) {
                *at = (*at).max(message.at);
            } else {
                activity.insert(id.to_string(), message.at);
            }
        }
    }
    let (agents, agent_page, agent_pages) = agents_tab(view, &activity, room.rows, page);
    let mut tabs = vec![agents, teams_tab(view, &activity)];
    // his computers only when he has several: with one, the voice screen already says when it cannot be reached
    if computers.len() > 1 {
        tabs.push(computers_tab(computers));
    }
    tabs.truncate(room.tabs as usize);
    tabs.iter_mut().for_each(|t| fit(&mut t.sections, room));
    let mut agent = agent.and_then(|id| agent_screen(view, said, id));
    if let Some(a) = agent.as_mut() {
        fit(&mut a.sections, room);
    }
    CarView { agent_page, agent_pages, paired: true, launch: Some(CarAct::Talk { agent: None, re: None, listen: false }), tabs, agent, voice }
}

/// The latest thing this agent said or the last recorded run of a named agent.
fn active(m: &DeskMember, activity: &HashMap<String, u64>) -> Option<u64> {
    activity.get(m.id.as_str()).copied().max(m.agent_card.last_run.as_ref().map(|run| run.at)).filter(|at| *at > 0)
}

fn agent_row(m: &DeskMember, colour: Option<u8>, at: Option<u64>) -> CarRow {
    CarRow { text: m.callsign.clone(), detail: at.map(super::computer_move::ago_words), picture: Some(CarPicture::Badge { badge: m.badge.clone(), colour }), act: Some(CarAct::Open { agent: m.id.clone() }) }
}

fn recent<'a>(m: &'a DeskMember, activity: &HashMap<String, u64>) -> (std::cmp::Reverse<Option<u64>>, &'a str, &'a str) {
    (std::cmp::Reverse(active(m, activity)), &m.callsign, &m.id)
}

/// One list of agents across all computers. The car's row limit bounds a page, not the whole roster.
fn agents_tab(view: &DeskView, activity: &HashMap<String, u64>, capacity: u32, page: u32) -> (CarTab, u32, u32) {
    let mut all: Vec<_> = view.rooms.iter().flat_map(|r| r.members.iter().map(move |m| (m, r.colour))).collect();
    all.sort_by(|(a, _), (b, _)| recent(a, activity).cmp(&recent(b, activity)));
    let everyone = CarRow { text: "Talk to everyone".into(), detail: None, picture: Some(CarPicture::Symbol { name: "mic.fill".into() }), act: Some(CarAct::Talk { agent: None, re: None, listen: true }) };
    // Leave one row for the next page when the whole list does not fit. With one row
    // the host puts the paging button in the navigation bar instead.
    let page_size = if capacity > 1 && all.len() + 1 > capacity as usize { capacity - 1 } else { capacity.max(1) } as usize;
    let pages = u32::try_from((all.len() + 1).div_ceil(page_size)).unwrap_or(u32::MAX);
    let page = page.min(pages - 1);
    let rows = std::iter::once(everyone)
        .chain(all.into_iter().map(|(m, colour)| agent_row(m, colour, active(m, activity))))
        .skip(page as usize * page_size).take(page_size.min(capacity as usize)).collect();
    let sections = vec![CarSection { header: None, rows }];
    (CarTab { kind: CarTabKind::Agents, title: "Agents".into(), symbol: "person.2.fill".into(), needs_you: waiting(view), sections }, page, pages)
}

/// Each team under its name, with the most recently active teams and members first.
fn teams_tab(view: &DeskView, activity: &HashMap<String, u64>) -> CarTab {
    let mut rooms: Vec<&DeskRoom> = view.rooms.iter().collect();
    rooms.sort_by_key(|r| (std::cmp::Reverse(r.members.iter().filter_map(|m| active(m, activity)).max()), &r.name, &r.id));
    let sections = rooms.into_iter().map(|r| {
        let mut members: Vec<_> = r.members.iter().collect();
        members.sort_by(|a, b| recent(a, activity).cmp(&recent(b, activity)));
        CarSection { header: Some(r.name.clone()), rows: members.into_iter().map(|m| agent_row(m, r.colour, active(m, activity))).collect() }
    }).collect();
    CarTab { kind: CarTabKind::Teams, title: "Teams".into(), symbol: "square.grid.2x2.fill".into(), needs_you: waiting(view), sections }
}

/// Each computer, in the order they were paired, and which cannot be reached.
fn computers_tab(computers: &[(DeskComputer, bool)]) -> CarTab {
    let rows = computers.iter().map(|(c, online)| CarRow { text: c.name.clone(), detail: (!online).then(|| "Can\u{2019}t reach".to_string()), picture: Some(CarPicture::Computer { picture: c.picture }), act: None }).collect();
    CarTab { kind: CarTabKind::Computers, title: "Computers".into(), symbol: "desktopcomputer".into(), needs_you: false, sections: vec![CarSection { header: None, rows }] }
}

fn waiting(view: &DeskView) -> bool {
    view.rooms.iter().flat_map(|r| r.members.iter()).any(|m| m.state == AgentState::Asking)
}

/// One agent: the answers its open question offers, reply and read aloud, then its latest lines, newest first.
/// Nothing for an agent that is no longer there.
fn agent_screen(view: &DeskView, said: &[ChatMessage], id: &str) -> Option<CarAgent> {
    let member = view.rooms.iter().flat_map(|r| r.members.iter()).find(|m| m.id == id)?;
    let lines: Vec<&ChatMessage> = said.iter().rev().filter(|m| !m.his && !m.fyi && m.agent.as_deref() == Some(id)).take(LATEST).collect();
    let question = said.iter().find(|m| !member.question_id.is_empty() && m.id == member.question_id && m.open);
    let mut sections = Vec::new();
    // an answer from here does not count for an agent that takes it only in its own session
    if let Some(q) = question.filter(|q| !q.answer_apart) {
        let rows: Vec<CarRow> = message_answer_buttons(q.permission, q.options.clone(), q.recommended, q.always.clone()).into_iter().map(|b| CarRow { text: b.words, detail: None, picture: None, act: Some(CarAct::Tap { message: q.id.clone(), tapped: b.tapped }) }).collect();
        if !rows.is_empty() {
            sections.push(CarSection { header: Some("Answer".into()), rows });
        }
    }
    let reply = CarRow { text: label_words(ButtonWords::Reply), detail: None, picture: Some(CarPicture::Symbol { name: "mic.fill".into() }), act: Some(CarAct::Talk { agent: Some(id.to_string()), re: question.map(|q| q.id.clone()), listen: true }) };
    let mut actions = vec![reply];
    // what is read is what it asks while it waits, else the newest thing it said
    if let Some(latest) = question.or(lines.first().copied()) {
        actions.push(CarRow { text: label_words(ButtonWords::ReadAloud), detail: None, picture: Some(CarPicture::Symbol { name: "speaker.wave.2.fill".into() }), act: Some(CarAct::Read { agent: id.to_string(), message: latest.id.clone() }) });
    }
    sections.push(CarSection { header: None, rows: actions });
    if !lines.is_empty() {
        let rows = lines.into_iter().map(|m| CarRow { text: airband_core::prose::clip(&airband_core::prose::plain(&m.text), LINE), detail: None, picture: None, act: Some(CarAct::Read { agent: id.to_string(), message: m.id.clone() }) }).collect();
        sections.push(CarSection { header: Some("Latest".into()), rows });
    }
    Some(CarAgent { id: id.to_string(), title: member.callsign.clone(), sections })
}

/// Keep to what the car can show: the first sections and rows, in the order they were put.
fn fit(sections: &mut Vec<CarSection>, room: CarRoom) {
    sections.truncate(room.sections as usize);
    let mut left = room.rows as usize;
    for s in sections.iter_mut() {
        s.rows.truncate(left);
        left -= s.rows.len();
    }
    sections.retain(|s| !s.rows.is_empty());
}

/// The most agents the voice screen's picture shows.
pub const CAR_FACES: usize = 9;

/// The voice screen for whoever he is looking at: one agent, or everyone.
fn voice(view: &DeskView) -> CarVoice {
    let member = view.focus.agent.as_ref().and_then(|id| view.rooms.iter().flat_map(|r| r.members.iter()).find(|m| m.id == *id));
    // the agents he is talking with: the one, the team he is looking at, or everyone; those working first
    let mut faces: Vec<CarFace> = view.rooms.iter()
        .filter(|r| view.focus.room.as_ref().is_none_or(|id| *id == r.id))
        .flat_map(|r| r.members.iter().map(move |m| (r, m)))
        .filter(|(_, m)| view.focus.agent.as_ref().is_none_or(|id| *id == m.id))
        .map(|(r, m)| CarFace { agent: m.id.clone(), callsign: m.callsign.clone(), badge: m.badge.clone(), colour: r.colour, working: m.state == AgentState::Working })
        .collect();
    faces.sort_by_key(|f| !f.working);
    // as the foot of the chat counts them; a view that lists nobody at work is said by its members' states
    let named: Vec<String> = faces.iter().filter(|f| f.working).map(|f| f.callsign.clone()).collect();
    let said = if view.working.is_empty() { working_words(named, 0) } else { summary(&view.working) };
    let busy = if said.is_empty() { String::new() } else { format!("{said}\u{2026}") };
    faces.truncate(CAR_FACES);
    let with = member.map(|m| m.callsign.clone());
    let button = |action, title: &str, symbol: &str| CarVoiceButton { action, title: title.into(), symbol: symbol.into() };
    let talk = button(CarVoiceAction::Talk, &label_words(ButtonWords::Talk), "mic.fill");
    // longest first, each once: the car shows the longest that fits
    let titles = |long: Option<String>, short: &str| long.into_iter().filter(|t| !t.is_empty() && t != short).chain([short.to_string()]).collect::<Vec<String>>();
    let states = vec![
        CarVoiceState { kind: CarVoiceKind::Ready, titles: titles(with.as_ref().map(|w| format!("Ready to talk to {w}")), "Ready to talk"), symbol: "mic".into(), badge: false, buttons: vec![talk.clone()] },
        CarVoiceState { kind: CarVoiceKind::Listening, titles: titles(with.as_ref().map(|w| format!("Listening, for {w}")), "Listening"), symbol: "mic.fill".into(), badge: false, buttons: vec![button(CarVoiceAction::Talk, "Send", "arrow.up"), button(CarVoiceAction::Cancel, "Cancel", "xmark")] },
        CarVoiceState { kind: CarVoiceKind::Sending, titles: vec!["Sending".into()], symbol: "arrow.up.circle.fill".into(), badge: false, buttons: Vec::new() },
        CarVoiceState { kind: CarVoiceKind::Speaking, titles: titles(with.as_ref().map(|w| format!("{w} is speaking")), "Speaking"), symbol: "speaker.wave.2.fill".into(), badge: with.is_some(), buttons: vec![talk, button(CarVoiceAction::Quiet, "Quiet", "speaker.slash.fill")] },
        CarVoiceState { kind: CarVoiceKind::Offline, titles: titles(Some(view.cannot_reach.clone()), "Offline"), symbol: "wifi.slash".into(), badge: false, buttons: Vec::new() },
    ];
    let agent = member.map(|m| m.id.clone());
    let with = with.unwrap_or_default();
    let top = if busy.is_empty() { with.clone() } else { busy.clone() };
    let top_faces: Vec<CarFace> = if faces.iter().any(|f| f.working) { faces.iter().filter(|f| f.working).cloned().collect() } else { faces.iter().filter(|f| Some(&f.agent) == agent.as_ref()).cloned().collect() };
    let no_mic = vec!["airband can\u{2019}t use the microphone".into(), "No microphone".into()];
    CarVoice { faces, busy, agent, with, states, end: "End".into(), top, top_faces, no_mic }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_number_counts_only_working_parents() {
        let mut workers: Vec<_> = (0..70).map(|i| DeskWorker {
            id: i.to_string(), callsign: format!("chat {i}"), badge: String::new(),
            colour: None, doing: None, managed: i >= 60, subagents: 0,
        }).collect();
        assert_eq!(summary(&workers), "60+10 agents are working");
        workers[0].subagents = 1;
        workers[60].subagents = 2;
        assert_eq!(summary(&workers), "60+13 agents are working");
        assert_eq!(summary(&workers[60..]), "12 active workers");
        assert_eq!(summary(&workers[69..]), "1 active worker");
        assert_eq!(summary(&[]), "");
    }

    #[test]
    fn who_is_working_says_their_subagents_after_a_plus() {
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(working_words(names(&[]), 3), "");
        assert_eq!(working_words(names(&["airband"]), 0), "airband is working");
        assert_eq!(working_words(names(&["airband"]), 3), "airband+3 is working");
        assert_eq!(working_words(names(&["shop", "site"]), 0), "shop and site are working");
        assert_eq!(working_words(names(&["shop", "site"]), 1), "2+1 agents are working");
        assert_eq!(working_words(names(&["a", "b", "c", "d", "e", "f", "g"]), 0), "7 agents are working");
        assert_eq!(working_words(names(&["a", "b", "c", "d", "e", "f", "g"]), 3), "7+3 agents are working");
    }

    fn car_view(view: &DeskView, said: &[ChatMessage], computers: &[(DeskComputer, bool)], agent: Option<&str>, room: CarRoom, page: u32) -> CarView {
        super::car_view(view, said, computers, agent, room, page, HashMap::new())
    }

    fn member(id: &str, state: AgentState, question: &str) -> DeskMember {
        DeskMember { agent_card: DeskAgentCard::default(), defined_as: None, defined_id: None, avatar: None, pinned: false, tasks: Vec::new(), taking_over: None, id: id.into(), callsign: id.into(), state, subagents: 0, doing: None, badge: id[..2].to_uppercase(), model: String::new(), effort: String::new(), number: String::new(), station: None, held: true, terminal: false, ends: false, gives_back: false, renames: false, archives: false, can_stop: false, move_to: Vec::new(), cannot_move: String::new(), move_to_computers: Vec::new(), unread: 0, question: String::new(), question_id: question.into(), harness: "h".into(), tool_name: String::new(), take_over: false }
    }
    fn room(id: &str, members: Vec<DeskMember>) -> DeskRoom {
        let state = members.first().map(|m| m.state).unwrap_or(AgentState::Idle);
        DeskRoom { id: id.into(), name: id.into(), state, agents: members.len() as u32, subagents: 0, doing: None, members, colour: Some(1), unread: 0, working: false }
    }
    fn view(rooms: Vec<DeskRoom>, focus: Option<&str>) -> DeskView {
        DeskView { unstarted: Vec::new(), mic: MicState::Shut, calling: false, banners: Vec::new(), latest: None, opening: None, paired: true, demo: false, online: true, connecting: false, no_agents: false, near: false, unreachable: DeskUnreachable::Reached, feed: Vec::new(), rooms, pinned: Vec::new(), listed: Vec::new(), unread: 0, several_computers: false, waiting_on_you: Default::default(), badge: None, unread_elsewhere: 0, poked: Vec::new(), quick: Vec::new(), sending: Vec::new(), takes: Vec::new(), stations: Vec::new(), colours: HashMap::new(), main_computer: None, choose_main: false, uploads: Vec::new(), held: Vec::new(), asking: None, intents: Vec::new(), commands: None, mentions: None, focus: DeskFocus { room: None, agent: focus.map(str::to_string) }, stoppable: None, stopping: None, agent_menu: None, team_menu: None, archived: Vec::new(), hidden: Vec::new(), workers: Vec::new(), dormant: Vec::new(), links: Vec::new(), poking: None, behind: Vec::new(), agents_open: false, whole: HashMap::new(), videos: HashMap::new(), working: Vec::new(), live: Vec::new(), new_agent: NewAgentDefaults::default(), tools: Vec::new(), cannot_reach: "Can\u{2019}t reach your computer.".into(), update: Vec::new(), no_way_in: None, composer: DeskComposer::default(), mic_readying: None, mic_opens: true, settings: None, tile: DeskTile::default(), context: None, reach: None, thread: None, builder: None, files: HashMap::new() }
    }
    fn said(id: &str, agent: &str, at: u64) -> ChatMessage {
        ChatMessage { seq: at, id: id.into(), at, his: false, from: agent.into(), group: String::new(), team: String::new(), room: String::new(), to: Vec::new(), to_agents: Vec::new(), needs_you: false, fyi: false, marks: Vec::new(), stalled: false, text: format!("**{id}** said"), long: false, queued: false, held_there: false, seen: None, options: Vec::new(), recommended: None, multiple: false, permission: false, always: None, pictures: Vec::new(), files: Vec::new(), links: Vec::new(), agent: Some(agent.into()), station: None, computer_name: None, open: false, badge: String::new(), colour: None, read: None, own_session: false, answer_apart: false, news: false, sending: false, peer: None, writer: ChatWho::default(), reader: None, starts: Fold::Folded, call: None, account: None }
    }
    fn computer(id: &str) -> DeskComputer {
        DeskComputer { id: id.into(), name: id.into(), shape: MachineShape::Mini, picture: ComputerPicture::Mini }
    }
    const ROOM: CarRoom = CarRoom { rows: 12, sections: 12, tabs: 5 };
    fn team() -> DeskView {
        view(vec![room("shop", vec![member("shop one", AgentState::Working, ""), member("shop two", AgentState::Asking, "q")]), room("api", vec![member("api one", AgentState::Idle, ""), member("api two", AgentState::Stalled, "")])], None)
    }
    fn texts(s: &CarSection) -> Vec<&str> {
        s.rows.iter().map(|r| r.text.as_str()).collect()
    }
    /// Every act on every screen the view has, with the screens up when it is tapped.
    fn acts(car: &CarView) -> Vec<(Vec<CarScreen>, CarAct)> {
        let on = |screens: Vec<CarScreen>, sections: &[CarSection]| sections.iter().flat_map(|s| s.rows.iter()).filter_map(|r| r.act.clone()).map(|a| (screens.clone(), a)).collect::<Vec<_>>();
        let mut all: Vec<(Vec<CarScreen>, CarAct)> = car.tabs.iter().flat_map(|t| on(vec![CarScreen::Tabs], &t.sections)).collect();
        all.extend(car.launch.clone().map(|a| (vec![CarScreen::Tabs], a)));
        if let Some(a) = &car.agent {
            all.extend(on(vec![CarScreen::Tabs, CarScreen::Agent], &a.sections));
        }
        all
    }

    #[test]
    fn the_most_recent_agents_come_first_across_teams_in_one_section() {
        let now = live::now_ms();
        let said = [said("older", "api one", now - 120_000), said("fresh", "shop two", now), said("earliest", "shop two", now - 600_000)];
        let car = car_view(&team(), &said, &[], None, ROOM, 0);
        let agents = &car.tabs[0];
        assert!(agents.needs_you);
        assert_eq!(agents.sections.len(), 1);
        assert_eq!(agents.sections[0].header, None);
        assert_eq!(texts(&agents.sections[0]), ["Talk to everyone", "shop two", "api one", "api two", "shop one"]);
        let rows = &agents.sections[0].rows;
        assert_eq!(rows[1].detail.as_deref(), Some("now"));
        assert_eq!(rows[2].detail.as_deref(), Some("2 minutes ago"));
        assert!(rows[3].detail.is_none());
        assert_eq!(rows[1].picture, Some(CarPicture::Badge { badge: "SH".into(), colour: Some(1) }));
        let teams = &car.tabs[1];
        assert_eq!(teams.sections.iter().map(|s| s.header.as_deref().unwrap()).collect::<Vec<_>>(), ["shop", "api"]);
        assert_eq!(texts(&teams.sections[0]), ["shop two", "shop one"]);
    }

    #[test]
    fn computers_have_a_tab_only_when_there_are_several_and_say_which_cannot_be_reached() {
        assert_eq!(car_view(&team(), &[], &[(computer("mini"), true)], None, ROOM, 0).tabs.len(), 2);
        let car = car_view(&team(), &[], &[(computer("mini"), true), (computer("studio"), false)], None, ROOM, 0);
        let tab = &car.tabs[2];
        assert_eq!(tab.kind, CarTabKind::Computers);
        assert_eq!(tab.sections[0].rows.iter().map(|r| r.detail.clone()).collect::<Vec<_>>(), [None, Some("Can\u{2019}t reach".into())]);
        assert!(tab.sections[0].rows.iter().all(|r| r.act.is_none()));
    }

    #[test]
    fn it_opens_on_the_voice_screen_ready_to_talk_and_unpaired_it_only_says_so() {
        let car = car_view(&team(), &[], &[], None, ROOM, 0);
        assert_eq!(car.launch, Some(CarAct::Talk { agent: None, re: None, listen: false }));
        let mut none = team();
        none.paired = false;
        let car = car_view(&none, &[], &[], Some("shop one"), ROOM, 0);
        assert_eq!(car.launch, None);
        assert_eq!(car.agent, None);
        assert!(car.tabs.iter().flat_map(|t| t.sections.iter()).flat_map(|s| s.rows.iter()).all(|r| r.act.is_none()));
    }

    #[test]
    fn a_waiting_agent_offers_the_answers_its_question_has_then_reply_and_read_then_its_latest_lines() {
        let mut q = said("q", "shop two", 5);
        (q.needs_you, q.open, q.permission) = (true, true, true);
        let lines = vec![said("a", "shop two", 1), said("b", "shop one", 2), said("c", "shop two", 3), said("d", "shop two", 4), q];
        let car = car_view(&team(), &lines, &[], Some("shop two"), ROOM, 0);
        let agent = car.agent.unwrap();
        assert_eq!(agent.title, "shop two");
        assert_eq!(agent.sections[0].header.as_deref(), Some("Answer"));
        assert_eq!(texts(&agent.sections[0]), ["Allow", "Deny"]);
        assert_eq!(agent.sections[0].rows[1].act, Some(CarAct::Tap { message: "q".into(), tapped: Tapped::Deny }));
        assert_eq!(texts(&agent.sections[1]), ["Reply", "Read aloud"]);
        // his reply answers the question; reading aloud reads it
        assert_eq!(agent.sections[1].rows[0].act, Some(CarAct::Talk { agent: Some("shop two".into()), re: Some("q".into()), listen: true }));
        assert_eq!(agent.sections[1].rows[1].act, Some(CarAct::Read { agent: "shop two".into(), message: "q".into() }));
        // its own lines, newest first, three at most, in plain short words
        assert_eq!(texts(&agent.sections[2]), ["q said", "d said", "c said"]);
    }

    #[test]
    fn a_question_answered_only_in_its_own_session_offers_no_answers_and_options_come_as_offered() {
        let mut q = said("q", "shop two", 5);
        (q.open, q.options, q.answer_apart) = (true, vec!["Ship it".into(), "Wait".into()], true);
        let car = car_view(&team(), std::slice::from_ref(&q), &[], Some("shop two"), ROOM, 0);
        assert_eq!(texts(&car.agent.unwrap().sections[0]), ["Reply", "Read aloud"]);
        q.answer_apart = false;
        let car = car_view(&team(), &[q], &[], Some("shop two"), ROOM, 0);
        let agent = car.agent.unwrap();
        // its answers, then the one that hands it back to the agent, as on the phone
        assert_eq!(texts(&agent.sections[0]), ["Ship it", "Wait", "YOLO"]);
        assert_eq!(agent.sections[0].rows[0].act, Some(CarAct::Tap { message: "q".into(), tapped: Tapped::Option { index: 0 } }));
        assert_eq!(agent.sections[0].rows[2].act, Some(CarAct::Tap { message: "q".into(), tapped: Tapped::YourCall }));
    }

    #[test]
    fn an_agent_with_nothing_said_offers_reply_only_and_one_gone_has_no_screen() {
        let car = car_view(&team(), &[], &[], Some("api one"), ROOM, 0);
        let agent = car.agent.unwrap();
        assert_eq!(agent.sections.len(), 1);
        assert_eq!(texts(&agent.sections[0]), ["Reply"]);
        assert_eq!(car_view(&team(), &[], &[], Some("gone"), ROOM, 0).agent, None);
    }

    #[test]
    fn a_long_line_is_cut_short() {
        let mut long = said("a", "api one", 1);
        long.text = "word ".repeat(60);
        let car = car_view(&team(), &[long], &[], Some("api one"), ROOM, 0);
        let line = &car.agent.unwrap().sections[1].rows[0].text;
        assert!(line.chars().count() <= LINE && line.ends_with('\u{2026}'));
    }

    #[test]
    fn nothing_on_any_screen_puts_up_more_than_three() {
        let mut q = said("q", "shop two", 5);
        (q.open, q.permission) = (true, true);
        let lines = vec![said("a", "shop two", 1), q];
        let several = [(computer("mini"), true), (computer("studio"), false)];
        for agent in [None, Some("shop two"), Some("api one")] {
            let car = car_view(&team(), &lines, &several, agent, ROOM, 0);
            for (mut screens, act) in acts(&car) {
                assert!(car_fits(screens.clone()));
                if let Some(next) = act.opens() {
                    screens.push(next);
                }
                assert!(car_fits(screens.clone()), "{act:?}");
                assert!(screens.len() as u32 <= CAR_DEPTH);
            }
            // an agent's screen opens no other agent's screen
            assert!(car.agent.iter().flat_map(|a| a.sections.iter()).flat_map(|s| s.rows.iter()).all(|r| !matches!(r.act, Some(CarAct::Open { .. }))));
        }
        assert!(!car_fits(vec![CarScreen::Tabs, CarScreen::Agent, CarScreen::Agent]));
        assert!(!car_fits(vec![CarScreen::Tabs, CarScreen::Agent, CarScreen::Voice, CarScreen::Voice]));
        assert!(!car_fits(vec![CarScreen::Tabs, CarScreen::Voice, CarScreen::Agent]));
        assert!(!car_fits(vec![CarScreen::Agent]));
        assert!(car_fits(vec![CarScreen::Tabs, CarScreen::Agent, CarScreen::Alert]));
        assert!(!car_fits(vec![CarScreen::Tabs, CarScreen::Voice, CarScreen::Alert]));
        assert!(!car_fits(Vec::new()));
    }

    #[test]
    fn under_the_voice_screen_picking_an_agent_talks_with_it_and_puts_up_nothing_more() {
        let car = car_view(&team(), &[], &[], None, ROOM, 0);
        for (screens, act) in acts(&car) {
            let under = car_under_voice(act.clone());
            match act {
                // the microphone is left as it is: picking never opens or closes it
                CarAct::Open { agent } => assert_eq!(under, CarAct::Talk { agent: Some(agent), re: None, listen: false }),
                other => assert_eq!(under, other),
            }
            // nothing but the voice screen that is up already, over the lists
            let mut up = screens.clone();
            up.push(CarScreen::Voice);
            assert!(car_fits(up));
            assert!(under.opens().is_none_or(|s| s == CarScreen::Voice));
        }
    }

    #[test]
    fn every_agent_is_reachable_on_cars_that_fit_few_rows_or_only_one_section() {
        for rows in [1, 2, 3, 10] {
            let room = CarRoom { rows, sections: 1, tabs: 1 };
            let last = car_view(&team(), &[], &[], None, room, u32::MAX);
            assert_eq!(last.agent_page + 1, last.agent_pages);
            let mut names = Vec::new();
            for page in 0..last.agent_pages {
                let car = car_view(&team(), &[], &[], None, room, page);
                assert_eq!(car.tabs.len(), 1);
                let section = &car.tabs[0].sections[0];
                assert!(section.rows.len() <= rows as usize);
                names.extend(section.rows.iter().map(|row| row.text.clone()));
            }
            assert_eq!(names, ["Talk to everyone", "api one", "api two", "shop one", "shop two"]);
        }
    }

    #[test]
    fn the_voice_screen_names_the_agent_he_is_talking_with() {
        let car = car_view(&view(team().rooms, Some("shop two")), &[], &[], None, ROOM, 0);
        assert_eq!(car.voice.with, "shop two");
        assert_eq!(car.voice.states[0].titles, ["Ready to talk to shop two", "Ready to talk"]);
        assert!(car.voice.states.iter().all(|s| s.buttons.len() <= 2));
        let car = car_view(&team(), &[], &[], None, ROOM, 0);
        assert_eq!(car.voice.agent, None);
        assert_eq!(car.voice.states[0].titles, ["Ready to talk"]);
        assert_eq!(car.voice.states[4].titles, ["Can\u{2019}t reach your computer.", "Offline"]);
        assert_eq!(car_voice_kind(RadioStatus::Idle, MicState::Open), CarVoiceKind::Listening);
        assert_eq!(car_voice_kind(RadioStatus::Idle, MicState::Shut), CarVoiceKind::Ready);
        assert_eq!(car_voice_kind(RadioStatus::Listening, MicState::Shut), CarVoiceKind::Ready);
        assert_eq!(car_voice_kind(RadioStatus::Listening, MicState::Closing), CarVoiceKind::Sending);
        assert_eq!(car_voice_kind(RadioStatus::Offline, MicState::Reply), CarVoiceKind::Listening);
    }

    #[test]
    fn the_voice_screen_says_who_is_working_and_shows_their_badges() {
        // everyone: those working first, on their team's colour
        let car = car_view(&team(), &[], &[], None, ROOM, 0);
        assert_eq!(car.voice.busy, "shop one is working…");
        // the top says who is working, with only their badges
        assert_eq!(car.voice.top, car.voice.busy);
        assert!(!car.voice.top_faces.is_empty() && car.voice.top_faces.iter().all(|f| f.working));
        let faces: Vec<_> = car.voice.faces.iter().map(|f| (f.badge.as_str(), f.working, f.colour)).collect();
        assert_eq!(faces[0], ("SH", true, Some(1)));
        assert_eq!(faces.len(), 4);
        // two by name, more by how many
        let two = view(vec![room("shop", vec![member("shop one", AgentState::Working, ""), member("shop two", AgentState::Working, "")])], None);
        assert_eq!(car_view(&two, &[], &[], None, ROOM, 0).voice.busy, "shop one and shop two are working…");
        let many = view(vec![room("big", (0..12).map(|n| member(&format!("ag{n}"), AgentState::Working, "")).collect())], None);
        let car = car_view(&many, &[], &[], None, ROOM, 0);
        assert_eq!(car.voice.busy, "12 agents are working…");
        assert_eq!(car.voice.faces.len(), CAR_FACES);
        // talking with one: only that one
        let car = car_view(&view(team().rooms, Some("shop two")), &[], &[], None, ROOM, 0);
        assert_eq!(car.voice.faces.iter().map(|f| f.agent.as_str()).collect::<Vec<_>>(), ["shop two"]);
        assert_eq!(car.voice.busy, "");
        // the top of the screen: nobody working, so who he is talking with, and its badge
        assert_eq!(car.voice.top, "shop two");
        assert_eq!(car.voice.top_faces.iter().map(|f| f.agent.as_str()).collect::<Vec<_>>(), ["shop two"]);
        // nobody working
        let quiet = view(vec![room("api", vec![member("api one", AgentState::Idle, "")])], None);
        assert_eq!(car_view(&quiet, &[], &[], None, ROOM, 0).voice.busy, "");
    }
}
