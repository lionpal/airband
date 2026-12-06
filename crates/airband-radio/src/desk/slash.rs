//! The box he types in, when it starts with `/`: the commands and skills of the agent his words would go to, as
//! its tool lists them, narrowed to the names that hold what he has typed after the `/`. Picking one puts
//! `/name ` in the box for him to add what it is given. Only the ones that run from his phone are offered.
//! When his words would go to no one agent (he is looking at everyone, or at a team), those of every agent in
//! view are offered, each with the agent it is of: picking one takes him to that agent.
//!
//! The list is already here when he types `/`: each agent's last list is kept on the phone (`commands.json`), so
//! it shows the moment the app opens; it is asked of the agent's computer as soon as the agent is in a roster and
//! no list of it is here, as soon as his words would go to that agent (he opens its chat, or picks one of its
//! messages), again when its tool lists them anew or the agent is taken over (the roster says so), and again,
//! behind the one it shows, each time the list opens, which is when its computer looks at whether the files they
//! come from changed. What he types after the `/` narrows the list here, on the phone.
//!
//! An agent opened at the computer shows its list too, so he sees what there is; when none of it runs from here,
//! one line says so, with the way to take it over when it can be. A message that names one of those is not sent
//! as words: it stays in the box with that line.
use super::*;
use airband_core::commands::{Command, Commands, NEUTRAL, Runs, Terms, matching, names_command, naming, typed};

/// The most agents whose lists the phone keeps: the ones got most lately stay.
const KEPT_AGENTS: usize = 64;
/// The most of one agent's list the phone keeps and shows.
const KEPT_ITEMS: usize = 400;
/// The most agents a roster has their lists asked for ahead, of those with none here.
const AHEAD: usize = 8;

/// What `commands.json` holds (`airband.kept.commands/1`): each agent's list as its computer last gave it, with
/// the roster's word for that list then, newest last.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct KeptLists {
    lists: Vec<KeptList>,
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct KeptList {
    agent: String,
    listed: u64,
    items: Vec<Command>,
}
impl airband_core::schema::Versioned for KeptLists {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.commands", oldest: 1, newest: 1 };
}
impl airband_io::kept::Keepable for KeptLists {}

/// What the box holds and what is known of the list it opens.
#[derive(Default)]
pub(crate) struct Slash {
    /// What is in the box now, and the one agent his words would go to (none when they would not go to one).
    pub(super) text: String,
    agent: Option<String>,
    /// The agent the list is open for, while it is open (`Some(None)`: open, for no one agent).
    open_for: Option<Option<String>>,
    /// Each agent's list as its computer last gave it, by the agent's id.
    got: HashMap<String, Got>,
    /// How many times each agent's list has been asked for: only the answer to the latest ask is taken, so
    /// an older answer that arrives late never stands over a newer one.
    asks: HashMap<String, u64>,
    /// The roster's word for each agent's list ([`listed`]) when it was last asked for.
    asked_at: HashMap<String, u64>,
    /// The agents whose lists came, in the order they last came: the newest are the ones kept.
    order: Vec<String>,
    /// He sent a message naming one that runs only at its computer, and it was kept in the box: the list stays
    /// open on that one while the box holds it.
    held_back: Option<String>,
    /// `commands.json`.
    file: crate::kept::File<KeptLists>,
}

enum Got {
    Asking,
    Have(Vec<Command>),
    Failed(String),
}

/// The list as the box shows it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CommandsView {
    /// What the agent's tool calls them, as a heading.
    pub title: String,
    pub items: Vec<CommandOffer>,
    /// One line instead of a list, when there is nothing to pick and something to say why.
    pub note: Option<String>,
    /// The list is being asked for and none is here yet.
    pub asking: bool,
    /// The agent to take over for these to run from here, when none of them runs from here now and it can be
    /// taken over ([`Desk::take_over`]).
    pub take_over: Option<String>,
}

/// One he can pick.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CommandOffer {
    pub name: String,
    /// What it does, in its own words.
    pub about: String,
    /// What it is given after its name, when it says.
    pub hint: Option<String>,
    /// What its tool calls its kind ("skill"), when that is known.
    pub kind: Option<String>,
    /// What the box holds once it is picked.
    pub insert: String,
    /// It runs when sent from here; one that does not is shown so he sees what there is.
    pub runs: bool,
    /// The agent it is of, when the list is of several agents': picking it takes him to that agent.
    pub agent: Option<AgentPick>,
}

/// An agent, as a list he picks from shows it: picking it takes him to that agent (`look(room, id)`).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AgentPick {
    pub id: String,
    /// Its room: the team he is taken to with it.
    pub room: String,
    pub callsign: String,
    pub badge: String,
    pub colour: Option<u8>,
}

impl AgentPick {
    pub(super) fn of(state: &State, a: &ChatAgent) -> Self {
        Self { id: a.id.clone(), room: a.room.clone(), callsign: a.callsign.clone(), badge: a.badge.clone(), colour: state.colour(&a.room) }
    }
}

/// What he is told in place of a list.
const NO_AGENTS: &str = "No agents here yet.";
const NONE_FROM_HERE: &str = "None of these agents can run any from here yet.";
pub(super) const NOT_FROM_HERE: &str = "This agent was opened at the computer, so these run only there. Agents airband starts run them from here.";
pub(super) const TAKE_OVER_FIRST: &str = "This agent was opened at the computer, so these run only there. Take it over to run them from here.";
const NONE_LISTED: &str = "Its tool has not listed any yet.";
const NO_MATCH: &str = "Nothing by that name.";

/// What a tool calls these, by its id, from the catalogue on this phone.
fn terms(tool: &str) -> Option<Terms> {
    airband_core::catalog::current().tools.iter().find(|t| t.id == tool).map(|t| t.commands.clone()).filter(|t| !t.term.is_empty())
}

/// The roster's word for an agent's list: it changes when its tool lists them anew, and when the agent is taken
/// over or given back (what runs from here changes with how it is reached).
fn listed(a: &ChatAgent) -> u64 {
    a.commands.wrapping_mul(2) | u64::from(a.held)
}

impl Slash {
    /// The lists kept on this device, in `dir`: each shows at once, and is asked for again behind it.
    pub(super) fn open(dir: &str) -> Slash {
        // a list kept here is the computer's to give again: one that cannot be read is not worth a word to him
        let (kept, file) = crate::kept::File::<KeptLists>::open(dir, "commands.json", "Your agents' commands", "Your agents' commands are not kept if the app closes.");
        let mut slash = Slash { file, ..Slash::default() };
        for list in kept.lists.into_iter().rev().take(KEPT_AGENTS).rev() {
            slash.asked_at.insert(list.agent.clone(), list.listed);
            slash.order.push(list.agent.clone());
            slash.got.insert(list.agent, Got::Have(list.items.into_iter().take(KEPT_ITEMS).collect()));
        }
        slash
    }
    /// What `commands.json` is to hold now: the lists that came, newest last, as many as are kept.
    fn save(&self) -> crate::kept::Save {
        let lists = self.order.iter().rev().take(KEPT_AGENTS).rev().filter_map(|id| match self.got.get(id) {
            Some(Got::Have(items)) => Some(KeptList { agent: id.clone(), listed: self.asked_at.get(id).copied().unwrap_or_default(), items: items.clone() }),
            _ => None,
        });
        self.file.save_as(KeptLists { lists: lists.collect() })
    }
    /// Keep the lists of these agents alone: an agent no computer has any more is let go. The save, when one went.
    fn only(&mut self, agents: &std::collections::HashSet<String>) -> Option<crate::kept::Save> {
        let had = self.order.len();
        self.got.retain(|id, _| agents.contains(id));
        self.asks.retain(|id, _| agents.contains(id));
        self.asked_at.retain(|id, _| agents.contains(id));
        self.order.retain(|id| agents.contains(id));
        (self.order.len() < had).then(|| self.save())
    }
    /// The lists of the demo's agents go, and the box is empty: what is kept of his own agents stays.
    pub(super) fn forget(&mut self, agents: &std::collections::HashSet<String>) -> Option<crate::kept::Save> {
        (self.text, self.agent, self.open_for, self.held_back) = (String::new(), None, None, None);
        let had = self.order.len();
        self.got.retain(|id, _| !agents.contains(id));
        self.asks.retain(|id, _| !agents.contains(id));
        self.asked_at.retain(|id, _| !agents.contains(id));
        self.order.retain(|id| !agents.contains(id));
        (self.order.len() < had).then(|| self.save())
    }
    /// The agents of a roster that have no list here and none asked for: theirs is asked for ahead, a few at a
    /// time, so it is here before he opens one.
    fn ahead(&mut self, agents: &[(String, u64)]) -> Vec<(String, u64)> {
        let new: Vec<(String, u64)> = agents.iter().filter(|(id, _)| !self.got.contains_key(id)).take(AHEAD).cloned().collect();
        new.into_iter().filter_map(|(id, listed)| self.due(&id, listed, false)).collect()
    }
    /// Whether a message he sends to `agent` names one of its commands that runs only at its computer: such a
    /// message is kept in the box, as sent it would reach the agent as words.
    fn holds_back(&mut self, text: &str, agent: Option<&str>) -> bool {
        let (Some(name), Some(agent)) = (names_command(text), agent) else { return false };
        let back = matches!(self.got.get(agent), Some(Got::Have(all)) if all.iter().any(|c| c.name == name && c.runs != Runs::Here));
        self.held_back = back.then(|| text.to_string());
        back
    }
    /// The box now holds `text`, for `agent`. `lists` are the agents whose lists matter, each with the roster's
    /// count of its tool's lists: the one agent, or every agent in view when there is no one agent. Answers with
    /// the agents whose list is to be asked for, and the number of each ask: never on a timer. For one agent its
    /// list is asked for as soon as his words go to it; for several, only once the list opens.
    fn typed(&mut self, text: String, agent: Option<String>, lists: &[(String, u64)]) -> Vec<(String, u64)> {
        if self.held_back.as_ref().is_some_and(|t| *t != text) {
            self.held_back = None;
        }
        let open = naming(&text).is_some();
        let was = self.open_for.clone();
        (self.text, self.agent) = (text, agent.clone());
        self.open_for = open.then(|| agent.clone());
        if agent.is_none() && !open {
            return Vec::new();
        }
        let opened = open && was != self.open_for;
        lists.iter().filter_map(|(id, listed)| self.due(id, *listed, opened)).collect()
    }
    /// The ask for this agent's list, when one is due: once his words would go to it; again when its tool lists
    /// them anew, and when the list opens (behind the one it shows, or after one that failed); not again while an
    /// ask is out.
    fn due(&mut self, id: &str, listed: u64, opened: bool) -> Option<(String, u64)> {
        let relisted = self.asked_at.get(id) != Some(&listed);
        let due = match self.got.get(id) {
            None => true,
            Some(Got::Asking) => relisted,
            Some(Got::Have(_) | Got::Failed(_)) => opened || relisted,
        };
        if !due {
            return None;
        }
        if !matches!(self.got.get(id), Some(Got::Have(_))) {
            self.got.insert(id.to_string(), Got::Asking);
        }
        self.asked_at.insert(id.to_string(), listed);
        let ask = self.asks.entry(id.to_string()).or_default();
        *ask += 1;
        Some((id.to_string(), *ask))
    }
    /// An answer to ask number `ask` for this agent's list: taken when it is the latest ask. A list asked for
    /// again behind the one shown stays when the new ask fails: what it had is still better than why not.
    /// The save, when a list came.
    fn settle(&mut self, agent: String, ask: u64, got: Got) -> Option<crate::kept::Save> {
        let keep = matches!(got, Got::Failed(_)) && matches!(self.got.get(&agent), Some(Got::Have(_)));
        if self.asks.get(&agent) != Some(&ask) || keep {
            return None;
        }
        let got = match got {
            Got::Have(items) => Got::Have(items.into_iter().take(KEPT_ITEMS).collect()),
            other => other,
        };
        let came = matches!(got, Got::Have(_));
        if came {
            self.order.retain(|id| *id != agent);
            self.order.push(agent.clone());
        }
        self.got.insert(agent, got);
        came.then(|| self.save())
    }
}

#[uniffi::export]
impl Desk {
    /// What is in the box he types in, and the one agent his words would go to (the one he is looking at, or the
    /// one whose message he picked); none when they would not go to one. Told whenever either changes, and when
    /// the roster does. While the box holds `/` and the start of a name, the view offers that agent's commands
    /// ([`DeskView::commands`]); its list is fetched before then, as soon as his words would go to it. The first
    /// letter in an empty box is when he began them ([`super::began`]).
    pub fn typing(&self, text: String, agent: Option<String>) {
        // The lists above the box (commands, agents for an "@" word) are the only things on screen that go by what
        // the box holds. The host is told only when one is different: a letter typed into a message draws nothing
        // again.
        let lists = |state: &State| (view(state), super::mention::view(state));
        let before = {
            let mut state = self.shared.state.lock().unwrap();
            state.box_holds(&text);
            lists(&state)
        };
        box_now(&self.shared, text, agent);
        let after = lists(&self.shared.state.lock().unwrap());
        if before != after {
            self.shared.host.changed();
        }
    }
}

/// What the commands of an agent of this tool are called, for the way into the list beside the box
/// ([`super::DeskComposer::commands_title`]): that tool's word for them, or a word for any tool's when his words
/// would not go to one agent.
pub(super) fn title_for(tool: Option<&str>) -> String {
    tool.and_then(terms).map_or_else(|| NEUTRAL.to_string(), |t| t.term)
}

/// The box holds `text`, for `agent`: their list is asked for when one is due.
fn box_now(shared: &Arc<Shared>, text: String, agent: Option<String>) {
    let asks: Vec<_> = {
        let mut state = shared.state.lock().unwrap();
        let lists: Vec<(String, u64)> = match &agent {
            Some(id) => vec![(id.clone(), state.everyone().into_iter().find(|a| a.id == *id).map_or(0, listed))],
            None => in_view(&state).into_iter().map(|a| (a.id.clone(), listed(a))).collect(),
        };
        let asked = state.slash.typed(text, agent, &lists);
        asked.into_iter().filter_map(|(id, n)| state.radio_with_agent(&id).map(|radio| (id, n, radio))).collect()
    };
    ask(shared, asks);
}

/// Ask each agent's computer for its list, each on a thread of its own: each answer is taken when it is the
/// latest ask, and kept.
fn ask(shared: &Arc<Shared>, asks: Vec<(String, u64, Arc<Radio>)>) {
    for (id, n, radio) in asks {
        let shared = shared.clone();
        std::thread::spawn(move || {
            let got = match radio.commands(id.clone()) {
                Ok(Commands { items }) => Got::Have(items),
                Err(e) => Got::Failed(e.said()),
            };
            let save = shared.state.lock().unwrap().slash.settle(id, n, got);
            if let Some(lost) = save.and_then(|s| s.write(shared.chooser.kind())) {
                shared.host.note(lost, NoteLevel::Error);
            }
            shared.host.changed();
        });
    }
}

/// A computer's roster has come: the list of the agent his words go to is asked for again when the roster says
/// it changed, and the lists of agents with none here are asked for ahead.
pub(super) fn roster_came(shared: &Arc<Shared>) {
    let (text, agent, save, ahead) = {
        let mut state = shared.state.lock().unwrap();
        // what was kept for an agent no computer has any more goes, once every computer has said what it has
        let all_answered = !state.computers.is_empty() && state.computers.iter().all(|c| c.answered_at.is_some());
        let there: std::collections::HashSet<String> = state.everyone().into_iter().map(|a| a.id.clone()).collect();
        let save = if all_answered { state.slash.only(&there) } else { None };
        let everyone: Vec<(String, u64)> = state.everyone().into_iter().map(|a| (a.id.clone(), listed(a))).collect();
        let ahead = state.slash.ahead(&everyone);
        let ahead: Vec<_> = ahead.into_iter().filter_map(|(id, n)| state.radio_with_agent(&id).map(|radio| (id, n, radio))).collect();
        (state.slash.text.clone(), state.slash.agent.clone(), save, ahead)
    };
    if let Some(lost) = save.and_then(|s| s.write(shared.chooser.kind())) {
        shared.host.note(lost, NoteLevel::Error);
    }
    ask(shared, ahead);
    box_now(shared, text, agent);
}

/// Whether a message he sends to `agent` is to stay in the box: it names one of the agent's commands that runs
/// only at its computer. The list above the box then says why, and how to run it from here.
pub(super) fn held_back(shared: &Arc<Shared>, text: &str, agent: Option<&str>) -> bool {
    let back = shared.state.lock().unwrap().slash.holds_back(text, agent);
    if back {
        shared.host.changed();
    }
    back
}

/// The agents he is looking at when his words would go to no one of them: everyone, or the team he picked.
fn in_view(state: &State) -> Vec<&ChatAgent> {
    let mut all: Vec<&ChatAgent> = state.everyone().into_iter().filter(|a| state.focus.room.as_ref().is_none_or(|r| a.room == *r)).collect();
    all.sort_by(|a, b| a.callsign.cmp(&b.callsign));
    all
}

/// The commands of an agent that hold what he typed, as offers: the ones that run from his phone, or with
/// `all`, every one.
fn offers(terms: &Terms, list: &[Command], typed_name: &str, agent: Option<&AgentPick>, all: bool) -> Vec<CommandOffer> {
    let shown: Vec<Command> = list.iter().filter(|c| all || c.runs == Runs::Here).cloned().collect();
    matching(&shown, typed_name).into_iter().map(|c| CommandOffer { name: c.name.clone(), about: c.about.clone(), hint: c.hint.clone(), kind: terms.of(c.kind).map(String::from), insert: typed(&c.name), runs: c.runs == Runs::Here, agent: agent.cloned() }).collect()
}

/// What a tool calls these, or the word for any tool's.
fn terms_or_neutral(tool: &str) -> Terms {
    terms(tool).unwrap_or_else(|| Terms { term: NEUTRAL.into(), ..Terms::default() })
}

/// The list of every agent in view: each one's, after the one before, with the agent it is of.
fn several(state: &State, typed_name: &str) -> CommandsView {
    let agents = in_view(state);
    if agents.is_empty() {
        return CommandsView { title: NEUTRAL.into(), items: Vec::new(), note: Some(NO_AGENTS.into()), asking: false, take_over: None };
    }
    let mut items = Vec::new();
    let mut asking = false;
    for a in &agents {
        match state.slash.got.get(&a.id) {
            None | Some(Got::Asking) => asking = true,
            Some(Got::Failed(_)) => {}
            Some(Got::Have(all)) => items.extend(offers(&terms_or_neutral(&a.harness), all, typed_name, Some(&AgentPick::of(state, a)), false)),
        }
    }
    let note = (items.is_empty() && !asking).then(|| if typed_name.is_empty() { NONE_FROM_HERE } else { NO_MATCH }.to_string());
    CommandsView { title: NEUTRAL.into(), items, note, asking, take_over: None }
}

/// The list the box shows now; nothing while it is closed.
pub(super) fn view(state: &State) -> Option<CommandsView> {
    let slash = &state.slash;
    // a message kept in the box keeps the list open on the one it names
    let typed_name = naming(&slash.text).or_else(|| slash.held_back.as_deref().filter(|t| *t == slash.text).and_then(names_command))?;
    let agent = slash.agent.as_ref().and_then(|id| state.everyone().into_iter().find(|a| a.id == *id));
    let Some(agent) = agent else {
        return Some(several(state, typed_name));
    };
    let terms = terms_or_neutral(&agent.harness);
    let shown = |items: Vec<CommandOffer>, note: Option<&str>, asking: bool, take_over: bool| Some(CommandsView { title: terms.term.clone(), items, note: note.map(String::from), asking, take_over: take_over.then(|| agent.id.clone()) });
    match slash.got.get(&agent.id) {
        None | Some(Got::Asking) => shown(Vec::new(), None, true, false),
        Some(Got::Failed(why)) => shown(Vec::new(), Some(why), false, false),
        Some(Got::Have(all)) => {
            if all.is_empty() {
                return shown(Vec::new(), Some(NONE_LISTED), false, false);
            }
            if !all.iter().any(|c| c.runs == Runs::Here) {
                // shown, so he sees what there is, under the one line that says where they run
                let items = offers(&terms, all, typed_name, None, true);
                let note = if items.is_empty() { NO_MATCH } else if agent.take_over { TAKE_OVER_FIRST } else { NOT_FROM_HERE };
                return shown(items, Some(note), false, agent.take_over);
            }
            let items = offers(&terms, all, typed_name, None, false);
            let none = items.is_empty();
            shown(items, none.then_some(NO_MATCH), false, false)
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use airband_core::commands::{CommandKind, Source};

    /// Hand the list an agent's computer gave, as if it had arrived.
    pub(in crate::desk) fn arrived(state: &mut State, agent: &str, items: Vec<Command>) {
        let ask = state.slash.asks.entry(agent.into()).or_default();
        *ask += 1;
        let ask = *ask;
        let _kept = state.slash.settle(agent.into(), ask, Got::Have(items));
    }

    /// How many times this agent's list has been asked for.
    pub(in crate::desk) fn asked(state: &State, agent: &str) -> u64 {
        state.slash.asks.get(agent).copied().unwrap_or_default()
    }

    /// The list of this agent as it is while an ask is out and nothing has come: whatever an ask that already
    /// came back said is set aside.
    pub(in crate::desk) fn on_its_way(state: &mut State, agent: &str) {
        state.slash.got.insert(agent.into(), Got::Asking);
    }

    pub(in crate::desk) fn command(name: &str, runs: bool) -> Command {
        Command { name: name.into(), about: format!("about {name}"), hint: None, kind: Some(CommandKind::Skill), source: Some(Source::Project), runs: if runs { Runs::Here } else { Runs::AtComputer } }
    }

    #[test]
    fn its_list_is_asked_for_once_his_words_go_to_it_again_as_it_opens_or_is_listed_anew_and_closes_past_the_name() {
        let mut s = Slash::default();
        assert_eq!(s.typed(String::new(), None, &[]), vec![], "his words go to no one agent: nothing to ask");
        assert_eq!(s.typed(String::new(), Some("a".into()), &[("a".into(), 0)]), vec![("a".into(), 1)], "his words now go to it: asked for before he types");
        assert_eq!(s.typed("hel".into(), Some("a".into()), &[("a".into(), 0)]), vec![], "being asked: not again");
        let _ = s.settle("a".into(), 1, Got::Have(vec![command("review", true)]));
        assert_eq!(s.typed("hello".into(), Some("a".into()), &[("a".into(), 0)]), vec![], "here: not again while he types");
        assert_eq!(s.typed("/".into(), Some("a".into()), &[("a".into(), 0)]), vec![("a".into(), 2)], "opened: asked again behind the one shown");
        assert!(matches!(s.got.get("a"), Some(Got::Have(_))), "what it had is shown while it is asked again");
        assert_eq!(s.typed("/re".into(), Some("a".into()), &[("a".into(), 0)]), vec![], "still open: not asked again");
        assert_eq!(s.typed("/review main".into(), Some("a".into()), &[("a".into(), 0)]), vec![], "past the name: closed");
        assert!(s.open_for.is_none());
        assert_eq!(s.typed("/review main".into(), Some("a".into()), &[("a".into(), 1)]), vec![("a".into(), 3)], "its tool listed them anew");
        // an answer to an earlier ask arriving after a later one is not taken
        assert!(s.settle("a".into(), 2, Got::Failed("late".into())).is_none());
        assert!(matches!(s.got.get("a"), Some(Got::Have(_))));
        // the latest ask failing leaves the list it had
        assert!(s.settle("a".into(), 3, Got::Failed("offline".into())).is_none());
        assert!(matches!(s.got.get("a"), Some(Got::Have(_))));
        assert_eq!(s.typed("/".into(), Some("b".into()), &[("b".into(), 0)]), vec![("b".into(), 1)], "for another agent");
        assert_eq!(s.typed("hi".into(), None, &[("a".into(), 1), ("c".into(), 0)]), vec![], "for no one agent, closed: nothing asked");
        assert_eq!(s.typed("/".into(), None, &[("a".into(), 1), ("c".into(), 0)]), vec![("a".into(), 4), ("c".into(), 1)], "for no one agent, opened: every one in view");
        assert_eq!(s.typed("/r".into(), None, &[("a".into(), 1), ("c".into(), 0)]), vec![], "still open: not again");
    }

    fn dir(name: &str) -> String {
        let d = std::env::temp_dir().join(format!("airband-slash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.to_string_lossy().into_owned()
    }

    #[test]
    fn a_list_that_came_is_kept_on_the_phone_and_shown_at_once_after_it_opens_again_then_asked_for_only_when_the_roster_says_it_changed() {
        let d = dir("kept");
        let mut s = Slash::open(&d);
        assert_eq!(s.typed(String::new(), Some("a".into()), &[("a".into(), 4)]), vec![("a".into(), 1)]);
        assert!(matches!(s.settle("a".into(), 1, Got::Have(vec![command("clear", true), command("deploy", false)])).unwrap().saved(), airband_io::kept::Saved::Kept));
        // the app opens again: the list is here before anything is asked
        let mut again = Slash::open(&d);
        assert!(matches!(again.got.get("a"), Some(Got::Have(items)) if items.iter().map(|c| c.name.as_str()).collect::<Vec<_>>() == ["clear", "deploy"]));
        assert_eq!(again.typed(String::new(), Some("a".into()), &[("a".into(), 4)]), vec![], "the same word for its list: not asked");
        assert_eq!(again.typed("hi".into(), Some("a".into()), &[("a".into(), 6)]), vec![("a".into(), 1)], "the roster says it changed: asked, behind the one shown");
        assert!(matches!(again.got.get("a"), Some(Got::Have(_))));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn what_is_kept_is_bounded_and_the_lists_got_most_lately_stay() {
        let d = dir("bounded");
        let mut s = Slash::open(&d);
        let many: Vec<Command> = (0..KEPT_ITEMS + 50).map(|i| command(&format!("c{i}"), true)).collect();
        let mut last = None;
        for i in 0..KEPT_AGENTS + 10 {
            let id = format!("agent{i}");
            let n = s.due(&id, 0, false).unwrap().1;
            last = s.settle(id, n, Got::Have(many.clone()));
        }
        assert!(matches!(last.unwrap().saved(), airband_io::kept::Saved::Kept));
        let again = Slash::open(&d);
        assert_eq!(again.got.len(), KEPT_AGENTS);
        assert!(again.got.contains_key(&format!("agent{}", KEPT_AGENTS + 9)) && !again.got.contains_key("agent0"), "the oldest went");
        assert!(again.got.values().all(|g| matches!(g, Got::Have(items) if items.len() == KEPT_ITEMS)));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_roster_has_the_lists_of_agents_with_none_here_asked_for_ahead_a_few_at_a_time_and_once() {
        let mut s = Slash::default();
        let agents: Vec<(String, u64)> = (0..AHEAD + 3).map(|i| (format!("a{i}"), 0)).collect();
        assert_eq!(s.ahead(&agents).len(), AHEAD);
        assert_eq!(s.ahead(&agents).len(), 3, "the rest, next roster");
        assert!(s.ahead(&agents).is_empty(), "all asked: none again");
    }

    #[test]
    fn a_message_naming_one_that_runs_only_at_its_computer_is_held_back_and_one_that_runs_here_or_is_not_listed_is_not() {
        let mut s = Slash::default();
        let n = s.due("a", 0, false).unwrap().1;
        let _ = s.settle("a".into(), n, Got::Have(vec![command("clear", false), command("review", true)]));
        assert!(s.holds_back("/clear", Some("a")));
        assert!(s.holds_back("/clear now", Some("a")), "with what it is given");
        assert!(!s.holds_back("/review main", Some("a")), "runs from here");
        assert!(!s.holds_back("/unknown", Some("a")), "not one of its commands: words");
        assert!(!s.holds_back("clear the cache", Some("a")));
        assert!(!s.holds_back("/clear", None), "to no one agent");
        assert!(!s.holds_back("/clear", Some("b")), "no list of it here");
    }
}
