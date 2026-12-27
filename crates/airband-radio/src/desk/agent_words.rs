//! The words of a desktop app's screens for his agents: starting one (the computer, the coding tool, the folder),
//! its menus (Rename, Move to, Take over, Archive, End), the questions put before those, Poke, and an agent's task
//! list. The Mac's screens said these themselves; held here, Windows says them the same, and the Mac can take
//! them from here too.
use super::*;

/// What the screens about his agents say, word for word.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskAgentWords {
    /// The chat of everyone with a computer paired and no agents: over the button that starts one.
    pub no_agents: String,
    /// Starting one: the button, the window's title, and its parts.
    pub new_agent: String,
    pub computer: String,
    pub coding_agent: String,
    pub recent_folders: String,
    /// No computer picked yet, so no folders to show.
    pub pick_computer: String,
    /// The computer has no folder any coding tool worked in, and no projects folder.
    pub no_folders_yet: String,
    pub choose_folder: String,
    pub team: String,
    pub team_placeholder: String,
    pub start: String,
    pub cancel: String,
    /// Walking a computer's folders to the one an agent should work in.
    pub walk_title: String,
    pub up: String,
    pub no_folders_inside: String,
    pub make_folder: String,
    pub new_folder: String,
    pub back: String,
    /// The menu of one agent, at the top of its chat and on its row.
    pub stop: String,
    pub stop_doing: String,
    pub stop_yes: String,
    pub create_agent: String,
    pub rename: String,
    pub move_to: String,
    pub new_team: String,
    pub take_over: String,
    pub take_over_from_terminal: String,
    pub give_back: String,
    pub pin: String,
    pub unpin: String,
    pub archive: String,
    pub unarchive: String,
    /// Stop following it without ending it ([`Desk::hide_agent`]), and follow it again.
    pub hide: String,
    pub show: String,
    pub end: String,
    pub end_agent: String,
    pub end_yes: String,
    /// The boxes a name is typed in, and what they say under the title.
    pub name: String,
    pub rename_agent: String,
    pub rename_agent_line: String,
    pub rename_team: String,
    pub rename_team_line: String,
    /// The team menu's colours, which show its colour now.
    pub colour: String,
    pub move_yes: String,
    /// An agent given back to a terminal: what carries it on there, to copy.
    pub carry_on: String,
    pub copy: String,
    pub done: String,
    pub ok: String,
    /// What a take-over does, asked before it; and the same when it then answers, or sends what did not go.
    pub take_over_line: String,
    pub take_over_answer_line: String,
    pub take_over_send_line: String,
    pub take_over_and_answer: String,
    pub take_over_and_send: String,
    /// In place of the answers of a question an answer from here would not count for ([`ChatMessage::answer_apart`]).
    pub answer_apart: String,
    /// The agents he put away, at the foot of the list.
    pub archived: String,
    /// The agents he hid, under those.
    pub hidden: String,
    /// Poke: its button, once it went, and what it does.
    pub poke: String,
    pub poked: String,
    pub poke_hint: String,
    /// Letting a question go without answering it.
    pub ignore_question: String,
    /// Under an agent's name, for one known to run in a terminal of his.
    pub terminal: String,
    /// An agent's task list, opened from its ring.
    pub tasks: String,
    /// Opening a team's org and communication rules.
    pub org: String,
}

#[uniffi::export]
pub fn agent_words() -> DeskAgentWords {
    DeskAgentWords {
        no_agents: "Start a chat and talk to it hands-free.".into(),
        new_agent: "New chat".into(),
        computer: "Computer".into(),
        coding_agent: "Coding agent".into(),
        recent_folders: "Recent folders".into(),
        pick_computer: "Pick a computer to see its folders.".into(),
        no_folders_yet: "No coding agent has worked in a folder here yet.".into(),
        choose_folder: "Choose another folder".into(),
        team: "Team".into(),
        team_placeholder: "A short name, like shop".into(),
        start: "Start".into(),
        cancel: "Cancel".into(),
        walk_title: "Choose a folder".into(),
        up: "Up".into(),
        no_folders_inside: "No folders inside this one".into(),
        make_folder: "Make a new folder here".into(),
        new_folder: "New folder".into(),
        back: "Back".into(),
        stop: "Stop\u{2026}".into(),
        stop_doing: "Stop what it is doing".into(),
        stop_yes: "Stop".into(),
        create_agent: "Create agent".into(),
        rename: "Rename".into(),
        move_to: "Move to".into(),
        new_team: "New team".into(),
        take_over: "Take over".into(),
        take_over_from_terminal: "Take over from the terminal".into(),
        give_back: "Give back to the terminal".into(),
        pin: "Pin".into(),
        unpin: "Unpin".into(),
        archive: "Archive".into(),
        unarchive: "Unarchive".into(),
        hide: "Hide".into(),
        show: "Show".into(),
        end: "End\u{2026}".into(),
        end_agent: "End this agent".into(),
        end_yes: "End".into(),
        name: "Name".into(),
        rename_agent: "Rename agent".into(),
        rename_agent_line: "Say this name to talk to it.".into(),
        rename_team: "Rename team".into(),
        rename_team_line: "Its agents keep working in it.".into(),
        colour: "Color".into(),
        move_yes: "Move".into(),
        carry_on: "Carry it on in a terminal".into(),
        copy: "Copy".into(),
        done: "Done".into(),
        ok: "OK".into(),
        take_over_line: "Its terminal session ends and airband carries on the same conversation.".into(),
        take_over_answer_line: "Its terminal session ends and airband carries on the same conversation, then gives it your answer.".into(),
        take_over_send_line: "Its terminal session ends and airband carries on the same conversation, then sends this.".into(),
        take_over_and_answer: "Take over and answer".into(),
        take_over_and_send: "Take over and send".into(),
        answer_apart: "Answer this on your computer, or take it over and answer here.".into(),
        archived: "Archived".into(),
        hidden: "Hidden".into(),
        poke: "Poke".into(),
        poked: "Poked".into(),
        poke_hint: "Tells every agent that has stopped without finishing to keep going".into(),
        ignore_question: "Ignore this question".into(),
        terminal: "terminal".into(),
        tasks: "Tasks".into(),
        org: "Org & comms".into(),
    }
}

/// The words about one agent that name it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskAgentNamed {
    /// Asked before it is ended, and before it is taken over.
    pub end_title: String,
    pub take_over_title: String,
    /// Under the box a new team is named in, when it is moved to one.
    pub moves_to_it: String,
    /// Its pin, as a screen reader says it.
    pub pin: String,
    pub unpin: String,
    /// The button that opens its menu, as a screen reader says it.
    pub menu: String,
}

#[uniffi::export]
pub fn agent_named(callsign: String) -> DeskAgentNamed {
    DeskAgentNamed {
        end_title: format!("End {callsign}?"),
        take_over_title: format!("Take over {callsign}?"),
        moves_to_it: format!("{callsign} moves to it."),
        pin: format!("Pin {callsign}"),
        unpin: format!("Unpin {callsign}"),
        menu: format!("Menu for {callsign}"),
    }
}

/// The words about a folder he is choosing for a new agent, by the folder as he reads it ("~/Companies").
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskFolderWords {
    /// A new folder made inside it, called as the team is.
    pub new_folder_in: String,
    /// Under a new folder he walked to: where it will be made.
    pub inside: String,
    /// The button that takes the folder he walked to.
    pub use_it: String,
}

#[uniffi::export]
pub fn folder_words(shown: String) -> DeskFolderWords {
    DeskFolderWords { new_folder_in: format!("New folder in {shown}"), inside: format!("Inside {shown}"), use_it: format!("Use {shown}") }
}

/// A team's own new-agent button, as a screen reader says it; and a team in the Move to menu of an agent's row.
#[uniffi::export]
pub fn new_agent_in(team: String) -> String {
    format!("New chat in {team}")
}
#[uniffi::export]
pub fn move_to_team(team: String) -> String {
    format!("Move to {team}")
}

/// The line an agent's row shows while a take-over he asked for is under way, or why it failed; nothing when
/// none is.
#[uniffi::export]
pub fn taking_over_line(taking: Option<DeskTakeOver>) -> Option<String> {
    match taking? {
        DeskTakeOver::Taking => Some("Taking over\u{2026}".into()),
        DeskTakeOver::Failed { why } => Some(why),
    }
}

/// How far along a task list is: the share of its tasks done, from nothing to all of it.
#[uniffi::export]
pub fn tasks_share(tasks: Vec<AgentTask>) -> f64 {
    if tasks.is_empty() {
        return 0.0;
    }
    #[expect(clippy::cast_precision_loss, reason = "a task list is never long enough to lose a count")]
    let share = done(&tasks) as f64 / tasks.len() as f64;
    share
}

/// "3 of 5 tasks done": the ring, as a screen reader says it.
#[uniffi::export]
pub fn tasks_done(tasks: Vec<AgentTask>) -> String {
    format!("{} of {} tasks done", done(&tasks), tasks.len())
}

/// Where one task stands, as a screen reader says it after its title.
#[uniffi::export]
pub fn task_status_words(status: TaskStatus) -> String {
    match status {
        TaskStatus::Done => "done",
        TaskStatus::Active => "in progress",
        TaskStatus::Todo => "to do",
    }
    .into()
}

fn done(tasks: &[AgentTask]) -> usize {
    tasks.iter().filter(|t| t.status == TaskStatus::Done).count()
}
