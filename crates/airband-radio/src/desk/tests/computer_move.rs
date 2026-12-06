//! The words of moving an agent to another computer, how long ago, and a text that cannot be opened here
//! ([`super::super::computer_move`]).
use super::*;

#[test]
fn moving_to_another_computer_asks_whether_its_work_goes_too_and_names_where_it_ends() {
    let words = computer_move_words("shop one".into(), "Studio".into(), Some("Laptop".into()));
    assert_eq!((words.item.as_str(), words.title.as_str()), ("Move to Studio", "Move shop one to Studio?"));
    assert_eq!(words.line, "It carries on there and ends on Laptop once it\u{2019}s running. Its work is its branch and what isn\u{2019}t committed yet.");
    assert_eq!((words.with_work.as_str(), words.conversation_only.as_str(), words.cancel.as_str()), ("With its work", "Conversation only", "Cancel"));
    // a computer not named is called what it is
    for from in [None, Some(String::new())] {
        assert!(computer_move_words("shop one".into(), "Studio".into(), from).line.contains("ends on its computer once"));
    }
}

#[test]
fn how_long_ago_is_said_in_the_largest_whole_unit() {
    const MIN: u64 = 60_000;
    const DAY: u64 = 24 * 60 * MIN;
    let said: Vec<String> = [0, MIN, 5 * MIN, 61 * MIN, 3 * 60 * MIN, DAY + 1, 2 * DAY, 8 * DAY, 30 * DAY, 45 * DAY, 364 * DAY, 365 * DAY, 800 * DAY].into_iter().map(ago).collect();
    assert_eq!(said, ["now", "1 minute ago", "5 minutes ago", "1 hour ago", "3 hours ago", "yesterday", "2 days ago", "1 week ago", "4 weeks ago", "1 month ago", "11 months ago", "1 year ago", "2 years ago"]);
    // something said a moment from now, by a clock a little ahead, is now
    assert_eq!(ago_words(u64::MAX), "now");
}

#[test]
fn a_text_that_cannot_be_opened_here_is_copied_with_its_number_first() {
    let note = ContactNote { label: "Text the maker".into(), to: "+1 555 0100".into(), body: "About airband: ".into() };
    let by_hand = contact_by_hand(note.clone(), DeviceKind::Pc);
    assert_eq!(by_hand.copied, "+1 555 0100\n\nAbout airband: ");
    assert_eq!(by_hand.line, "Nothing on this PC sends texts. Paste the message into a text to +1 555 0100 on your phone.");
    let bare = contact_by_hand(ContactNote { body: String::new(), ..note }, DeviceKind::Mac);
    assert_eq!((bare.copied.as_str(), bare.title.as_str()), ("+1 555 0100", "Copied the number"));
    assert!(bare.line.starts_with("Nothing on this Mac"));
}

#[test]
fn an_error_that_names_the_device_names_a_pc_as_a_pc() {
    use crate::link::LinkError;
    assert_eq!(LinkError::Ended.told_on(DeviceKind::Pc), "the relay says this pairing was ended; pair this PC again");
    assert_eq!(LinkError::Forgotten.told_on(DeviceKind::Mac), "the relay no longer knows this Mac for that computer; pair this Mac again");
    assert_eq!(LinkError::Refused(airband_core::radio::wire::Refusal::not_allowed("")).told_on(DeviceKind::Pc), "your computer does not let this PC do that");
    // and the reason, when the computer gave one
    assert_eq!(LinkError::Refused(airband_core::radio::wire::Refusal::not_allowed("only a paired client may add another")).told_on(DeviceKind::Phone), "your computer does not let this phone do that: only a paired client may add another");
    // the phone's words are as they were
    assert_eq!(LinkError::Ended.told_on(DeviceKind::Phone), LinkError::Ended.told());
}
