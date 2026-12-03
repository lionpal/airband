//! The box he types in, when it starts with `/`: the commands and skills of the agent his words would go to, as
//! its tool lists them, narrowed to the names that hold what he has typed after the `/`. Picking one puts
//! `/name ` in the box for him to add what it is given. Only the ones that run from his phone are offered.
//! When his words would go to no one agent (he is looking at everyone, or at a team), those of every agent in
//! view are offered, each with the agent it is of: picking one takes him to that agent.
//!
//! The list is already here when he types `/`: it is asked of the agent's computer as soon as his words would go
//! to that agent (he opens its chat, or picks one of its messages), again when its tool lists them anew (the
//! roster's count for it changes), and again, behind the one it shows, each time the list opens, which is when its
//! computer looks at whether the files they come from changed.
use super::*;
use airband_core::commands::{Command, Commands, NEUTRAL, Runs, Terms, matching, naming, typed};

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
    /// The roster's count of its tool's lists, for each agent, when its list was last asked for.
    asked_at: HashMap<String, u64>,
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
const NOT_FROM_HERE: &str = "This agent was opened at the computer, so these run only there. Agents airband starts run them from here.";
const NONE_LISTED: &str = "Its tool has not listed any yet.";
const NO_MATCH: &str = "Nothing by that name.";

/// What a tool calls these, by its id, from the catalogue on this phone.
fn terms(tool: &str) -> Option<Terms> {
    airband_core::catalog::current().tools.iter().find(|t| t.id == tool).map(|t| t.commands.clone()).filter(|t| !t.term.is_empty())
}

impl Slash {
    /// Keep the lists of these agents alone: an agent no computer has any more is let go.
    fn only(&mut self, agents: &std::collections::HashSet<String>) {
        self.got.retain(|id, _| agents.contains(id));
        self.asks.retain(|id, _| agents.contains(id));
        self.asked_at.retain(|id, _| agents.contains(id));
    }
    /// The box now holds `text`, for `agent`. `lists` are the agents whose lists matter, each with the roster's
    /// count of its tool's lists: the one agent, or every agent in view when there is no one agent. Answers with
    /// the agents whose list is to be asked for, and the number of each ask: never on a timer. For one agent its
    /// list is asked for as soon as his words go to it; for several, only once the list opens.
    fn typed(&mut self, text: String, agent: Option<String>, lists: &[(String, u64)]) -> Vec<(String, u64)> {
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
    fn settle(&mut self, agent: String, ask: u64, got: Got) {
        let keep = matches!(got, Got::Failed(_)) && matches!(self.got.get(&agent), Some(Got::Have(_)));
        if self.asks.get(&agent) == Some(&ask) && !keep {
            self.got.insert(agent, got);
        }
    }
}

#[uniffi::export]
impl Desk {
    /// What is in the box he types in, and the one agent his words would go to (the one he is looking at, or the
    /// one whose message he picked); none when they would not go to one. Told whenever either changes, and when
    /// the roster does. While the box holds `/` and the start of a name, the view offers that agent's commands
    /// ([`DeskView::commands`]); its list is fetched before then, as soon as his words would go to it.
    pub fn typing(&self, text: String, agent: Option<String>) {
        // The lists above the box (commands, agents for an "@" word) are the only things on screen that go by what
        // the box holds. The host is told only when one is different: a letter typed into a message draws nothing
        // again.
        let lists = |state: &State| (view(state), super::mention::view(state));
        let before = lists(&self.shared.state.lock().unwrap());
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
            Some(id) => vec![(id.clone(), state.everyone().into_iter().find(|a| a.id == *id).map_or(0, |a| a.commands))],
            None => in_view(&state).into_iter().map(|a| (a.id.clone(), a.commands)).collect(),
        };
        let asked = state.slash.typed(text, agent, &lists);
        asked.into_iter().filter_map(|(id, n)| state.radio_with_agent(&id).map(|radio| (id, n, radio))).collect()
    };
    for (id, n, radio) in asks {
        let shared = shared.clone();
        std::thread::spawn(move || {
            let got = match radio.commands(id.clone()) {
                Ok(Commands { items }) => Got::Have(items),
                Err(e) => Got::Failed(e.said()),
            };
            shared.state.lock().unwrap().slash.settle(id, n, got);
            shared.host.changed();
        });
    }
}

/// A computer's roster has come: the list of the agent his words go to is asked for again when its tool has
/// listed them anew since it was.
pub(super) fn roster_came(shared: &Arc<Shared>) {
    let (text, agent) = {
        let mut state = shared.state.lock().unwrap();
        // what was kept for an agent no computer has any more goes
        let there: std::collections::HashSet<String> = state.everyone().into_iter().map(|a| a.id.clone()).collect();
        state.slash.only(&there);
        (state.slash.text.clone(), state.slash.agent.clone())
    };
    box_now(shared, text, agent);
}

/// The agents he is looking at when his words would go to no one of them: everyone, or the team he picked.
fn in_view(state: &State) -> Vec<&ChatAgent> {
    let mut all: Vec<&ChatAgent> = state.everyone().into_iter().filter(|a| state.focus.room.as_ref().is_none_or(|r| a.room == *r)).collect();
    all.sort_by(|a, b| a.callsign.cmp(&b.callsign));
    all
}

/// The commands of an agent that run from his phone and hold what he typed, as offers.
fn offers(terms: &Terms, all: &[Command], typed_name: &str, agent: Option<&AgentPick>) -> Vec<CommandOffer> {
    let runs: Vec<Command> = all.iter().filter(|c| c.runs == Runs::Here).cloned().collect();
    matching(&runs, typed_name).into_iter().map(|c| CommandOffer { name: c.name.clone(), about: c.about.clone(), hint: c.hint.clone(), kind: terms.of(c.kind).map(String::from), insert: typed(&c.name), agent: agent.cloned() }).collect()
}

/// What a tool calls these, or the word for any tool's.
fn terms_or_neutral(tool: &str) -> Terms {
    terms(tool).unwrap_or_else(|| Terms { term: NEUTRAL.into(), ..Terms::default() })
}

/// The list of every agent in view: each one's, after the one before, with the agent it is of.
fn several(state: &State, typed_name: &str) -> CommandsView {
    let agents = in_view(state);
    if agents.is_empty() {
        return CommandsView { title: NEUTRAL.into(), items: Vec::new(), note: Some(NO_AGENTS.into()), asking: false };
    }
    let mut items = Vec::new();
    let mut asking = false;
    for a in &agents {
        match state.slash.got.get(&a.id) {
            None | Some(Got::Asking) => asking = true,
            Some(Got::Failed(_)) => {}
            Some(Got::Have(all)) => items.extend(offers(&terms_or_neutral(&a.harness), all, typed_name, Some(&AgentPick::of(state, a)))),
        }
    }
    let note = (items.is_empty() && !asking).then(|| if typed_name.is_empty() { NONE_FROM_HERE } else { NO_MATCH }.to_string());
    CommandsView { title: NEUTRAL.into(), items, note, asking }
}

/// The list the box shows now; nothing while it is closed.
pub(super) fn view(state: &State) -> Option<CommandsView> {
    let slash = &state.slash;
    let typed_name = naming(&slash.text)?;
    let agent = slash.agent.as_ref().and_then(|id| state.everyone().into_iter().find(|a| a.id == *id));
    let Some(agent) = agent else {
        return Some(several(state, typed_name));
    };
    let terms = terms_or_neutral(&agent.harness);
    let shown = |items: Vec<CommandOffer>, note: Option<&str>, asking: bool| Some(CommandsView { title: terms.term.clone(), items, note: note.map(String::from), asking });
    match slash.got.get(&agent.id) {
        None | Some(Got::Asking) => shown(Vec::new(), None, true),
        Some(Got::Failed(why)) => shown(Vec::new(), Some(why), false),
        Some(Got::Have(all)) => {
            if all.is_empty() {
                return shown(Vec::new(), Some(NONE_LISTED), false);
            }
            if !all.iter().any(|c| c.runs == Runs::Here) {
                return shown(Vec::new(), Some(NOT_FROM_HERE), false);
            }
            let items = offers(&terms, all, typed_name, None);
            let none = items.is_empty();
            shown(items, none.then_some(NO_MATCH), false)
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
        state.slash.settle(agent.into(), ask, Got::Have(items));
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
        s.settle("a".into(), 1, Got::Have(vec![command("review", true)]));
        assert_eq!(s.typed("hello".into(), Some("a".into()), &[("a".into(), 0)]), vec![], "here: not again while he types");
        assert_eq!(s.typed("/".into(), Some("a".into()), &[("a".into(), 0)]), vec![("a".into(), 2)], "opened: asked again behind the one shown");
        assert!(matches!(s.got.get("a"), Some(Got::Have(_))), "what it had is shown while it is asked again");
        assert_eq!(s.typed("/re".into(), Some("a".into()), &[("a".into(), 0)]), vec![], "still open: not asked again");
        assert_eq!(s.typed("/review main".into(), Some("a".into()), &[("a".into(), 0)]), vec![], "past the name: closed");
        assert!(s.open_for.is_none());
        assert_eq!(s.typed("/review main".into(), Some("a".into()), &[("a".into(), 1)]), vec![("a".into(), 3)], "its tool listed them anew");
        // an answer to an earlier ask arriving after a later one is not taken
        s.settle("a".into(), 2, Got::Failed("late".into()));
        assert!(matches!(s.got.get("a"), Some(Got::Have(_))));
        // the latest ask failing leaves the list it had
        s.settle("a".into(), 3, Got::Failed("offline".into()));
        assert!(matches!(s.got.get("a"), Some(Got::Have(_))));
        assert_eq!(s.typed("/".into(), Some("b".into()), &[("b".into(), 0)]), vec![("b".into(), 1)], "for another agent");
        assert_eq!(s.typed("hi".into(), None, &[("a".into(), 1), ("c".into(), 0)]), vec![], "for no one agent, closed: nothing asked");
        assert_eq!(s.typed("/".into(), None, &[("a".into(), 1), ("c".into(), 0)]), vec![("a".into(), 4), ("c".into(), 1)], "for no one agent, opened: every one in view");
        assert_eq!(s.typed("/r".into(), None, &[("a".into(), 1), ("c".into(), 0)]), vec![], "still open: not again");
    }
}
