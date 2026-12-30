//! What a desktop app's Settings and first run say, and the few things about them each screen would otherwise
//! decide for itself: what each job's page is called and asks before it changes, the order of the pictures a
//! computer can have, how full an allowance has to be to be drawn as nearly gone, and how each way to a computer
//! is read out. The Mac's screens hold these words in Swift today; Windows reads them here, and the Mac can too.
use super::*;

/// The words a job is introduced and asked about with, on the first run and on its Settings page alike.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct JobWords {
    /// Its page in Settings.
    pub title: String,
    /// What it is for, at the top of its page and of its first-run screen.
    pub headline: String,
    /// What the list under that is a list of.
    pub label: String,
}

/// The words of one job, the same wherever it is shown.
#[uniffi::export]
pub fn job_words(job: ChoiceJob) -> JobWords {
    let (title, headline, label) = match job {
        ChoiceJob::Reads => ("Summaries", "Long messages, cut down to what you need to read.", "Model that writes the summaries"),
        ChoiceJob::Ears => ("Listening", "Talk to your agents.", "Model that writes down what you say"),
        ChoiceJob::Voice => ("Voice", "Your agents talk back.", "Model that speaks"),
    };
    JobWords { title: title.into(), headline: headline.into(), label: label.into() }
}

/// What Settings asks before it changes a job to another choice, and the button that agrees.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChoiceQuestion {
    pub title: String,
    pub button: String,
}

/// What Settings asks before it changes `job` to the choice called `name`: with a download first when choosing
/// it fetches that many megabytes ("Download Whisper (65 MB) and listen with it?").
#[uniffi::export]
pub fn choice_question(job: ChoiceJob, name: String, megabytes: Option<u32>) -> ChoiceQuestion {
    let fetch = megabytes.map(|mb| format!("Download {name} ({mb}\u{a0}MB) and "));
    let title = match (job, fetch) {
        (ChoiceJob::Reads, _) => format!("Have {name} write your summaries?"),
        (ChoiceJob::Ears, Some(fetch)) => format!("{fetch}listen with it?"),
        (ChoiceJob::Ears, None) => format!("Listen with {name} here?"),
        (ChoiceJob::Voice, Some(fetch)) => format!("{fetch}speak with it?"),
        (ChoiceJob::Voice, None) => format!("Speak with {name} here?"),
    };
    ChoiceQuestion { title, button: if megabytes.is_some() { "Download" } else { "Switch" }.into() }
}

/// A picture a computer can be drawn with, and what it is called in the list he picks it from.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PictureChoice {
    pub picture: ComputerPicture,
    pub name: String,
    /// One of the fun ones, listed after the computers.
    pub fun: bool,
}

/// Every picture a computer can have, in the order the picker shows them: computers, then fun ones.
#[uniffi::export]
pub fn computer_pictures() -> Vec<PictureChoice> {
    use ComputerPicture::*;
    let computers = [(Laptop, "Laptop"), (Mini, "Mac mini"), (Studio, "Mac Studio"), (Imac, "iMac"), (Pro, "Mac Pro"), (Tower, "PC tower"), (Pc, "PC"), (Plain, "Display"), (Server, "Server"), (Chip, "Chip")];
    let fun = [
        // animals
        (Cat, "Cat"),
        (Dog, "Dog"),
        (Fox, "Fox"),
        (Rabbit, "Rabbit"),
        (Panda, "Panda"),
        (Owl, "Owl"),
        (Frog, "Frog"),
        (Fish, "Fish"),
        (Octopus, "Octopus"),
        (Paw, "Paw"),
        // faces
        (Alien, "Alien"),
        (Ghost, "Ghost"),
        (Robot, "Robot"),
        (Skull, "Skull"),
        (Smiley, "Smiley"),
        // space and weather
        (Rocket, "Rocket"),
        (Ufo, "UFO"),
        (Planet, "Planet"),
        (Moon, "Moon"),
        (Sun, "Sun"),
        (Star, "Star"),
        (Cloud, "Cloud"),
        (Rainbow, "Rainbow"),
        (Bolt, "Bolt"),
        (Flame, "Flame"),
        // plants
        (Leaf, "Leaf"),
        (Tree, "Tree"),
        (Flower, "Flower"),
        (Mushroom, "Mushroom"),
        (Cactus, "Cactus"),
        // food
        (Pizza, "Pizza"),
        (Coffee, "Coffee"),
        (Donut, "Donut"),
        // things
        (Crown, "Crown"),
        (Gem, "Gem"),
        (Heart, "Heart"),
        (Music, "Music"),
        (Headphones, "Headphones"),
        (Game, "Game controller"),
        (Dice, "Dice"),
        (Anchor, "Anchor"),
    ];
    let computers = computers.into_iter().map(|(picture, name)| PictureChoice { picture, name: name.into(), fun: false });
    computers.chain(fun.into_iter().map(|(picture, name)| PictureChoice { picture, name: name.into(), fun: true })).collect()
}

/// How much of an allowance is used, as its bar is coloured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LimitLevel {
    /// Room left: the colour of at work.
    Room,
    /// Most of it gone: the colour of waiting.
    Most,
    /// Nearly all of it gone: red.
    NearlyAll,
}

/// How much of an allowance used is most of it, and nearly all of it.
const MOST_USED: f64 = 0.75;
const NEARLY_ALL_USED: f64 = 0.9;

/// How full an allowance is, `used` from 0 to 1, for the colour of its bar.
#[uniffi::export]
pub fn limit_level(used: f64) -> LimitLevel {
    match used {
        u if u >= NEARLY_ALL_USED => LimitLevel::NearlyAll,
        u if u >= MOST_USED => LimitLevel::Most,
        _ => LimitLevel::Room,
    }
}

/// One way to a computer read out: what it is called, and how it stands ("Through the relay: working, in use").
#[uniffi::export]
pub fn way_words(way: DeskWay, path: DeskPath, in_use: bool) -> String {
    let title = match way {
        DeskWay::Relay => "Through the relay",
        DeskWay::Near => "On this network",
    };
    let state = match path {
        DeskPath::Working if in_use => "working, in use".to_string(),
        DeskPath::Working => "working".into(),
        DeskPath::Failed { why } => format!("not working. {why}"),
        DeskPath::Trying => "trying".into(),
        DeskPath::Untried => "not tried yet".into(),
        DeskPath::Off => "off".into(),
    };
    format!("{title}: {state}")
}

/// What forgetting a computer asks first, by what it is called.
#[uniffi::export]
pub fn forget_question(name: String) -> String {
    format!("Forget {name}?")
}

/// Everything else a desktop app's Settings, its pages and the first run say.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SettingsWords {
    pub settings: String,
    /// The page of how his summaries are written, and its two buttons; what Reset asks first.
    pub summary_brief: String,
    pub save: String,
    pub reset: String,
    pub reset_question: String,
    pub not_saved: String,
    /// The coding tools he uses: their page, what it is for, and what it asks.
    pub coding_agents: String,
    pub tools_headline: String,
    pub tools_check: String,
    /// The first run's question of the coding agent he uses most.
    pub tools_first: String,
    /// Several of his coding tools can write his summaries with their sign-in, and none is chosen.
    pub which_sign_in: String,
    pub show_whole: String,
    pub show_whole_note: String,
    /// What is still being tried out, and its switches.
    pub experimental: String,
    pub peers: String,
    pub peers_start: String,
    /// Shown while the first is on: a session can be moved from one of his computers to another.
    pub peers_move: String,
    /// Every request for leave is allowed by itself, and what that takes in.
    pub approve_all: String,
    pub approve_all_note: String,
    /// Every question is left to the agent that asked it, and what that takes in.
    pub your_call_all: String,
    pub your_call_all_note: String,
    /// Auto-switching accounts on a usage limit, and the note reminding him to sign into multiple accounts.
    pub auto_switch_accounts: String,
    pub auto_switch_accounts_note: String,
    /// His computers: the one new agents start on, what it is for, and none chosen yet.
    pub computers: String,
    pub main_computer: String,
    pub main_computer_note: String,
    pub not_chosen: String,
    pub picture: String,
    pub forget: String,
    pub forget_note: String,
    /// Forgetting every one of them at once, what it asks, and what comes of it.
    pub forget_all: String,
    pub forget_all_question: String,
    pub forget_all_note: String,
    pub pair_another: String,
    pub keep_link_private: String,
    pub leave_demo: String,
    pub connection: String,
    pub accounts: String,
    pub privacy: String,
    pub privacy_at: String,
    pub terms: String,
    pub terms_at: String,
    pub acknowledgments: String,
    /// The heading over those three.
    pub about: String,
    /// The heading over the ways to write to the person who makes airband.
    pub support: String,
    /// Windows, or the Mac, keeps this app's notifications off: the way to its own settings for them.
    pub notifications_off: String,
    pub system_settings: String,
    /// Settings opened before any computer is paired has no list to go back to: the way out.
    pub close: String,
    /// A choice's card: the one that hears him while the listening model gets ready, what it needs typed, and
    /// its buttons.
    pub backup: String,
    pub key_kept: String,
    pub change_key: String,
    pub more_settings: String,
    pub use_it: String,
    pub more_services: String,
    pub stop: String,
    pub use_as_backup: String,
    pub stop_backup: String,
    pub hear_it: String,
    pub hear: String,
    pub cancel: String,
    pub sample_unplayable: String,
    /// The first run: its buttons, the download it asks about once, and its last screen.
    pub go_on: String,
    /// Where a phone scans the code: a desktop pastes the link.
    pub pair_here: String,
    pub back: String,
    pub not_now: String,
    pub computer_headline: String,
    pub computer_open: String,
    pub site: String,
    pub site_at: String,
    pub open_site: String,
    pub copy_site: String,
    pub computer_then: String,
    /// On a computer, the one his agents work on may be this one: the line for that. Nothing on a phone, which
    /// never is.
    pub computer_here: Option<String>,
    /// The accounts page.
    pub in_use: String,
    pub switch_to: String,
    pub checking: String,
    pub check_again: String,
    pub resets: String,
    pub add_account: String,
    pub add_account_command: String,
    pub copy: String,
    pub copied: String,
    pub not_switched: String,
    /// The connection page: the record to copy, and what is in it.
    pub copy_record: String,
    pub record_note: String,
    /// The picture of the device he holds, of the relay, and of his computer, on the connection page.
    pub this_device: String,
    pub relay: String,
}

/// The words on this kind of device: the record stays on it, and it is drawn as it.
#[uniffi::export]
pub fn settings_words(kind: DeviceKind) -> SettingsWords {
    SettingsWords {
        settings: "Settings".into(),
        summary_brief: "Summary instructions".into(),
        save: "Save".into(),
        reset: "Reset".into(),
        reset_question: "Go back to the usual instructions?".into(),
        not_saved: "That didn\u{2019}t save. Try again.".into(),
        coding_agents: "Coding agents".into(),
        tools_headline: "All your coding agents on one channel.".into(),
        tools_check: "Check the ones you use.".into(),
        tools_first: "airband runs on your computer. Which agent do you use there?".into(),
        which_sign_in: "Which sign-in writes your summaries?".into(),
        show_whole: "Show whole messages".into(),
        show_whole_note: "Messages read aloud stay short.".into(),
        experimental: "Experimental".into(),
        peers: "Agents on your computers can message each other".into(),
        peers_start: "Agents can start agents".into(),
        peers_move: "Computers can take sessions from each other".into(),
        approve_all: "Approve everything".into(),
        approve_all_note: "Every request with Allow is allowed at once, on all your computers, secret files included.".into(),
        your_call_all: "YOLO every question".into(),
        your_call_all_note: "Every question an agent asks is answered \u{201c}Do whatever you think is best\u{201d} at once, on all your computers.".into(),
        auto_switch_accounts: "Auto-switch accounts".into(),
        auto_switch_accounts_note: "Switch accounts and resume when a usage limit is hit. Make sure you\u{2019}re logged into more than one account on each computer.".into(),
        computers: "Computers".into(),
        main_computer: "Default computer".into(),
        main_computer_note: "New chats start here.".into(),
        not_chosen: "Not chosen".into(),
        picture: "Picture".into(),
        forget: "Forget".into(),
        forget_note: "Its agents leave this app. Pair it again any time.".into(),
        forget_all: "Forget every computer".into(),
        forget_all_question: "Forget every computer?".into(),
        forget_all_note: "Their agents leave this app. Pair them again any time.".into(),
        pair_another: "Pair a computer".into(),
        keep_link_private: "Keep the link private.".into(),
        leave_demo: "Leave the demo".into(),
        connection: "Connection".into(),
        accounts: "Accounts".into(),
        privacy: "Privacy policy".into(),
        privacy_at: "https://airband.dev/privacy".into(),
        terms: "Terms".into(),
        terms_at: "https://airband.dev/terms".into(),
        acknowledgments: "Acknowledgments".into(),
        about: "About".into(),
        support: "Support".into(),
        notifications_off: "Turn on notifications".into(),
        system_settings: "Open notification settings".into(),
        close: "Close".into(),
        backup: "Backup".into(),
        key_kept: "Uses the key you already gave".into(),
        change_key: "Change key".into(),
        more_settings: "More settings".into(),
        use_it: "Use it".into(),
        more_services: "More services".into(),
        stop: "Stop".into(),
        use_as_backup: "Use as backup".into(),
        stop_backup: "Stop using as backup".into(),
        hear_it: "Hear it".into(),
        hear: "Hear".into(),
        cancel: "Cancel".into(),
        sample_unplayable: "The sample could not be played.".into(),
        go_on: "Continue".into(),
        pair_here: "Paste link".into(),
        back: "Back".into(),
        not_now: "Not now".into(),
        computer_headline: "Last, your computer.".into(),
        computer_open: "On the computer where your agents work, open".into(),
        site: "airband.dev".into(),
        site_at: "https://airband.dev".into(),
        open_site: "Open it here".into(),
        copy_site: "Copy the address".into(),
        computer_then: "It shows how to install airband on that computer, then a link to paste here.".into(),
        computer_here: (kind != DeviceKind::Phone).then(|| format!("If that\u{2019}s {}, open it here.", kind.this())),
        in_use: "In use".into(),
        switch_to: "Switch to".into(),
        checking: "Checking\u{2026}".into(),
        check_again: "Check again".into(),
        resets: "resets".into(),
        add_account: "To add an account, run this on your computer:".into(),
        add_account_command: "airband accounts add".into(),
        copy: "Copy".into(),
        copied: "Copied".into(),
        not_switched: "It did not switch.".into(),
        copy_record: "Copy the connection record".into(),
        record_note: format!("Failed requests and sends, with times. None of your messages are in it, and it stays on {}.", kind.this()),
        this_device: kind.this_capital().into(),
        relay: "The relay".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_computer_is_told_its_agents_may_work_on_it() {
        assert_eq!(settings_words(DeviceKind::Phone).computer_here, None);
        assert_eq!(settings_words(DeviceKind::Mac).computer_here.as_deref(), Some("If that\u{2019}s this Mac, open it here."));
        assert_eq!(settings_words(DeviceKind::Pc).computer_here.as_deref(), Some("If that\u{2019}s this PC, open it here."));
    }
}
