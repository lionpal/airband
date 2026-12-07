//! What the tower tells him in words, in one place: every sentence a radio shows or reads out that is said from
//! more than one place, each made from what it is about. The words are short and plain, said to him ("you"),
//! and name airband in lower case.
use super::*;

/// Something the tower tells him.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Say<'a> {
    /// His words were for agents, and none is running on this computer.
    NobodyRunning,
    /// The agent he named or picked is not running.
    NotRunning,
    /// airband no longer runs the agent it was running itself.
    NoLongerHeld,
    /// He carried on in a terminal of his own a session airband ran: his words go there from now.
    BackInTerminal,
    /// He is asked who his words are for, among these.
    WhoFor(&'a [String]),
    /// His words read as for this many agents, which he did not call on together: all of them, or which one.
    WhoForAll(usize),
    /// There is no line he last heard to say again, or more of.
    NothingToRepeat,
    /// No model could read his answer just now, and what it answers still waits.
    Unread(Waiting),
    /// Whether what he said was answered could not be read from the records, so it is not answered now.
    RecordsUnchecked,
    /// This computer's settings cannot be read, and why.
    SettingsUnread(&'a str),
    /// A team of this name is already here or on another of his computers.
    TeamNameTaken(&'a str),
    /// Another agent here or on another of his computers is called this.
    AgentNameTaken(&'a str),
    /// The team is not on this computer any more.
    TeamGone,
    /// The team is not on this computer any more, or its folder is gone.
    TeamOrFolderGone,
    /// An agent airband was to run has no team it can go in, and what became of it.
    NoTeam(Unteamed),
    /// A folder he picked cannot be opened.
    FolderUnopened,
    /// A picture could not be read, and why.
    PictureUnread,
    /// A video he attached could not be read.
    VideoUnread,
    /// A file an agent sent him could not be read.
    FileUnread,
    /// Who his words reached, and who they did not, by name.
    SentTo { sent: &'a [String], failed: &'a [String] },
    /// His words wait for agents on a choice at their own keyboard (by name), and did not reach others.
    HeldAtKeyboard { held: &'a [String], failed: &'a [String] },
    /// What to say to start an agent with work to do: in this project, or with none named.
    HowToLaunch(Option<&'a str>),
    /// A project he made is ready, and how to start an agent in it.
    ProjectReady(&'a str),
    /// A request for leave: what it asks, and how it ended (nothing while it waits).
    Leave { what: &'a str, ended: Option<permit::RequestEnded> },
    /// What a request for leave asked, with neither the question nor how it ended: the head of its line.
    Asked { what: &'a str },
    /// His answer to a request for leave, taken: allowed or refused.
    Answered { allow: bool },
    /// His answer to a question of an agent's, taken.
    SentToIt,
    /// He answered a "Who is that for?" whose words are no longer held, for this reason: nothing was sent.
    Stale(airband_core::radio::Stale),
}

/// What waits on his answer when no model could read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Waiting {
    /// An idea, for which project it is for.
    Project,
    /// An idea, for which way of starting an agent starts it.
    Launcher,
    /// An idea, for what its new project is called.
    Name,
    /// What he said first, for who it is for.
    FirstWords,
}

/// What became of an agent airband was to run that has no team it can go in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Unteamed {
    /// It was not started.
    NotStarted,
}

impl Say<'_> {
    /// The words.
    pub(super) fn said(&self) -> String {
        match *self {
            Say::NobodyRunning => "No agents are running.".into(),
            Say::NotRunning => "That agent is no longer running.".into(),
            Say::NoLongerHeld => "airband is no longer running this agent.".into(),
            Say::BackInTerminal => "Back in your terminal.".into(),
            Say::WhoFor(names) => airband_core::radio::rules::who_for(names),
            Say::WhoForAll(count) => airband_core::radio::rules::who_for_all(count),
            Say::NothingToRepeat => "Nothing to repeat yet.".into(),
            Say::Unread(waiting) => match waiting {
                Waiting::Project => "That could not be read just now, so the idea is still waiting. Say the project again.".into(),
                Waiting::Launcher => "That could not be read just now, so the idea is still waiting. Say which again.".into(),
                Waiting::Name => "That could not be read just now, so the idea is still waiting. Say the name again.".into(),
                Waiting::FirstWords => "That could not be read just now, so what you said first is still waiting. Say who it is for again.".into(),
            },
            Say::RecordsUnchecked => "This computer could not check its records just now. It is sent again in a moment.".into(),
            Say::SettingsUnread(why) => format!("This computer's settings cannot be read right now: {why}"),
            Say::TeamNameTaken(name) => format!("There is already a team called {name}, here or on another of your computers."),
            Say::AgentNameTaken(name) => airband_core::radio::rules::agent_name_taken(name),
            Say::TeamGone => "That team is not on this computer any more.".into(),
            Say::TeamOrFolderGone => "That team is not on this computer any more, or its folder is gone.".into(),
            Say::NoTeam(what) => match what {
                Unteamed::NotStarted => "It has no team airband can put it in.".into(),
            },
            Say::FolderUnopened => "That folder cannot be opened from here.".into(),
            Say::PictureUnread => "airband could not read that picture.".into(),
            Say::VideoUnread => "airband could not read that video.".into(),
            Say::FileUnread => "airband could not read that file.".into(),
            Say::SentTo { sent, failed } => airband_core::radio::rules::sent_to(sent, failed),
            Say::HeldAtKeyboard { held, failed } => {
                let waits = format!("Held: {} {} on a choice at the computer. It goes once that\u{2019}s answered.", airband_core::radio::rules::list(held), if held.len() == 1 { "is" } else { "are" });
                if failed.is_empty() { waits } else { format!("{waits} Could not reach {}.", airband_core::radio::rules::list(failed)) }
            }
            Say::HowToLaunch(Some(project)) => format!("What should it do? Say launch {project}, then the task."),
            Say::HowToLaunch(None) => "What should it do? Say launch, then the task.".into(),
            Say::ProjectReady(name) => format!("{name} is ready. Say launch {name}, then what it should do."),
            Say::Leave { what, ended } => format!("{}{}", Say::Asked { what }.said(), leave_ending(ended)),
            // words that end a sentence of their own (a message it would send) take no second stop
            Say::Asked { what } if what.ends_with(['.', '?', '!', '\u{2026}']) => format!("Wants to {what}"),
            Say::Asked { what } => format!("Wants to {what}."),
            Say::Answered { allow } => airband_core::radio::rules::answered(allow).into(),
            Say::SentToIt => "Sent to it.".into(),
            Say::Stale(why) => match why {
                airband_core::radio::Stale::Sent => "That was sent already.".into(),
                airband_core::radio::Stale::LetGo => "You answered that already.".into(),
                airband_core::radio::Stale::NotHeld => "Those words are no longer here. Say them again.".into(),
            },
        }
    }
}

/// Why the tower does not allow something, said after "your computer does not let this phone do that: " on his
/// radio (`airband-radio`'s `LinkError`), so in lower case and with no stop, and in the log line that says it
/// was refused. Never a bare "not allowed": he cannot do anything about a no that does not say why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shut {
    /// A route kept per radio, asked by a caller that names none: the tower's own token, without the radio header.
    NoRadioNamed,
    /// Adding or removing a client, asked other than sealed with a paired client's key.
    ClientsSealedOnly,
    /// Asked with a channel no pairing on this computer has (one unpaired while the request was on its way).
    NotAClient,
    /// Introducing his computers to each other, with that turned off here.
    PeersOff,
    /// Another computer of his asked for something other than what computers ask of each other.
    NotForPeers,
    /// Another computer's request, kept by the relay while this one was away: a computer waits for its answer.
    NotKeptForPeers,
    /// A paired radio's sealed request for a route that is not a radio's.
    NotARadioRoute,
    /// A request at an address on a network that is not a paired radio's sealed one.
    SealedOnlyHere,
}

impl Shut {
    /// The words.
    pub(crate) fn said(self) -> &'static str {
        match self {
            Shut::NoRadioNamed => "the request did not say which phone or computer it is from",
            Shut::ClientsSealedOnly => "devices are added and disconnected only from a device paired with this computer",
            Shut::NotAClient => "this computer is no longer paired with the device that asked",
            Shut::PeersOff => "linking your computers is turned off on this one",
            Shut::NotForPeers => "another of your computers can only send messages to agents here, and move sessions when you let it",
            Shut::NotKeptForPeers => "another computer's request is never kept for later",
            Shut::NotARadioRoute => "that is only for airband on this computer",
            Shut::SealedOnlyHere => "on this network airband takes only a paired device's sealed requests",
        }
    }

    /// Refused with these words.
    pub(crate) fn refusal(self) -> airband_core::radio::wire::Refusal {
        airband_core::radio::wire::Refusal::not_allowed(self.said())
    }
}

/// How the line of a request for leave ends: asking while it waits, and how it ended once it is over.
fn leave_ending(ended: Option<permit::RequestEnded>) -> &'static str {
    use permit::RequestEnded;
    match ended {
        None => " Allow?",
        Some(RequestEnded::AtKeyboard) => " It's asking at the keyboard now.",
        Some(RequestEnded::SettledThere) => " Settled at the keyboard.",
        Some(RequestEnded::RanOut) => " Its time ran out.",
        Some(RequestEnded::RefusedByTool) => " Its tool refused it.",
        Some(RequestEnded::ToolLost) => " Lost touch with its tool.",
        Some(RequestEnded::Replaced) => " It asked something newer.",
        Some(RequestEnded::Gone) => " It stopped waiting for your answer.",
        Some(RequestEnded::AgentGone) => " The agent ended.",
        Some(RequestEnded::Other) => " It's over.",
        Some(RequestEnded::TowerRestarted) => " airband restarted before you answered.",
        Some(RequestEnded::Allowed) => " Allowed.",
        Some(RequestEnded::Refused) => " Refused.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_his_words_reached_is_said_by_how_many_and_who() {
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (one, four, two) = (names(&["shop one"]), names(&["a", "b", "c", "d"]), names(&["a", "b"]));
        assert_eq!(Say::SentTo { sent: &one, failed: &[] }.said(), "Sent to shop one.");
        assert_eq!(Say::SentTo { sent: &four, failed: &[] }.said(), "Sent to all 4.");
        assert_eq!(Say::SentTo { sent: &[], failed: &two }.said(), "Could not reach a and b.");
        assert_eq!(Say::SentTo { sent: &one, failed: &two }.said(), "Sent to shop one. Could not reach a and b.");
    }

    #[test]
    fn a_request_for_leave_says_how_it_ended_and_its_answer_the_same_word() {
        assert_eq!(Say::Leave { what: "run `make`", ended: None }.said(), "Wants to run `make`. Allow?");
        assert_eq!(Say::Asked { what: "run `make`" }.said(), "Wants to run `make`.");
        assert_eq!(Say::Leave { what: "run `make`", ended: Some(permit::RequestEnded::Allowed) }.said(), format!("Wants to run `make`. {}", Say::Answered { allow: true }.said()));
        assert_eq!(Say::Leave { what: "run `make`", ended: Some(permit::RequestEnded::Refused) }.said(), format!("Wants to run `make`. {}", Say::Answered { allow: false }.said()));
    }
}
