//! Words the iPhone and Mac screens held themselves that the Windows app draws too, here so every app says them
//! alike: the who-for card's way to send to every agent it read his words as for, and which of a message's
//! pictures the full-screen viewer shows.

/// The button on the who-for card that sends his held words to all `count` agents his computer read them as for
/// ([`super::DeskAsk::all`], [`super::Desk::choose_all`]).
#[uniffi::export]
pub fn send_to_all(count: u32) -> String {
    format!("Send to all {count}")
}

/// Which of a message's pictures is shown full screen, for a screen reader: "2 of 4". `shown` counts from 1.
#[uniffi::export]
pub fn picture_place(shown: u32, count: u32) -> String {
    format!("{shown} of {count}")
}
