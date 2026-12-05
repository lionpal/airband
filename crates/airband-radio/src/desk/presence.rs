//! A desktop app outside its window: what its icon in the notification area and its menu say, the banner an agent
//! waiting on him has while he is on a call (the phone's on its lock screen), the way to Talk from anywhere, and
//! opening at sign-in, so his agents still reach him with the window closed. Decided here so every desktop says
//! them the same, as the phone's tile, banners and Talk shortcut do.
use super::*;
use super::desktop::needs_you;

/// The words of a desktop app outside its window.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskPresenceWords {
    /// The icon's menu: the window back, the microphone opened, and the app ended.
    pub show: String,
    pub talk: String,
    pub quit: String,
    /// The little window from the icon: the window back, and an agent answered aloud.
    pub open: String,
    pub answer: String,
    /// It, when nothing is going on: nobody waits on him, no news, nobody at work.
    pub quiet: String,
    /// The Talk task in the app's menu from its taskbar button, and what it does.
    pub talk_task: String,
    pub talk_task_note: String,
    /// Settings: open at sign-in, and why it is on unless he turns it off.
    pub at_sign_in: String,
    pub at_sign_in_note: String,
    /// Settings: the keys for Talk work in every app, not only while the window is in front.
    pub talk_anywhere: String,
    /// The keys could not be had: another app has them.
    pub keys_taken: String,
}

/// The words of a desktop app outside its window. `keys` is how the host writes its keys for Talk.
#[uniffi::export]
pub fn presence_words(keys: String) -> DeskPresenceWords {
    DeskPresenceWords {
        show: "Show airband".into(),
        talk: label_words(ButtonWords::Talk),
        quit: "Quit airband".into(),
        open: "Open airband".into(),
        answer: "Answer".into(),
        quiet: "Nothing going on.".into(),
        talk_task: label_words(ButtonWords::Talk),
        talk_task_note: "Opens the microphone so you can speak to your agents.".into(),
        at_sign_in: "Open airband when you sign in".into(),
        at_sign_in_note: "It waits in the notification area, so an agent that needs you can tell you with the window closed.".into(),
        talk_anywhere: format!("{keys} talks from any app"),
        keys_taken: format!("Another app uses {keys}."),
    }
}

/// What the app's icon in the notification area says when he points at it: how many agents wait on him, as the
/// icon's number counts them ([`DeskView::badge`]).
#[uniffi::export]
pub fn tray_words(waiting: u32) -> String {
    let words = waiting_words(waiting);
    if words.is_empty() { "airband".into() } else { format!("airband \u{b7} {words}") }
}

/// The address that opens the microphone to talk, for a shortcut outside the app.
#[uniffi::export]
pub fn talk_address() -> String {
    "airband://talk".into()
}

/// The address that answers one agent aloud, by its id: its question is read and the microphone opens.
#[uniffi::export]
pub fn answer_address(agent: String) -> String {
    url::Url::parse_with_params("airband://answer", [("agent", agent.as_str())]).map(String::from).unwrap_or_else(|_| "airband://answer".into())
}

/// A banner, as a desktop shows it: a notification that stays up while the agent waits on him on a call.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskBannerNotice {
    /// What it is kept under: one per agent, so newer words take its place.
    pub tag: String,
    pub agent: String,
    /// That it needs him, and how many more do.
    pub title: String,
    pub body: String,
    pub badge: String,
    /// Its one button, and the address it opens: the agent answered aloud.
    pub answer: String,
    pub address: String,
}

/// The banner for an agent waiting on him on a call ([`DeskView::banners`]); `waiting` is how many are.
#[uniffi::export]
pub fn banner_notice(banner: DeskBanner, waiting: u32) -> DeskBannerNotice {
    let title = if waiting > 1 { format!("{}, and {} more", needs_you(&banner.callsign), waiting - 1) } else { needs_you(&banner.callsign) };
    let address = answer_address(banner.agent.clone());
    DeskBannerNotice { tag: notice_tag(format!("banner-{}", banner.agent)), agent: banner.agent, title, body: banner.line, badge: banner.badge, answer: "Answer".into(), address }
}
