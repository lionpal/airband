//! Writing to the person who makes airband: from the bottom of every list he picks from, when what he wants is
//! not on it, and from Settings, where WhatsApp is offered beside the text. Who that is and where a message goes
//! are the catalogue's (`catalog/contact/`); the host only opens a new text message, or the link, this gives it.
use super::*;
use airband_core::catalog::Contact;

/// Where he writes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ContactFrom {
    /// The list of coding tools.
    Tools,
    /// The list of what does one of the jobs he chooses for.
    Job { job: ChoiceJob },
    /// Settings, with nothing in particular in mind.
    Settings,
}

/// A text message to the person who makes airband, ready to open.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ContactNote {
    /// What the row that opens it says.
    pub label: String,
    /// The number it goes to.
    pub to: String,
    /// What the message starts with, for him to finish. Empty when there is nothing to say for him.
    pub body: String,
}

/// A link that opens a chat with the person who makes airband in another app, ready to open.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ContactLink {
    /// What the button that opens it says.
    pub label: String,
    /// The address to open, whole (`https://wa.me/...`): WhatsApp opens it where it is installed, its web page
    /// where not.
    pub url: String,
}

/// The ways to write to him from Settings, side by side: a text message, and WhatsApp where the catalogue gives
/// him a WhatsApp number.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ContactWays {
    pub text: ContactNote,
    pub whatsapp: Option<ContactLink>,
}

/// The text message to open from `from`. Nothing when this build names no one to write to.
pub(crate) fn note(from: ContactFrom) -> Option<ContactNote> {
    Some(note_to(&airband_core::catalog::contact()?, from))
}

/// The ways to write to him from Settings. Nothing when this build names no one to write to.
pub(crate) fn ways() -> Option<ContactWays> {
    Some(ways_to(&airband_core::catalog::contact()?))
}

fn ways_to(who: &Contact) -> ContactWays {
    let text = note_to(who, ContactFrom::Settings);
    let whatsapp = who.whatsapp_link(&text.body).map(|url| ContactLink { label: format!("WhatsApp {}", who.name.trim()), url });
    ContactWays { text, whatsapp }
}

fn note_to(who: &Contact, from: ContactFrom) -> ContactNote {
    let name = who.name.trim();
    let wanted = match from {
        ContactFrom::Tools => Some("a coding agent"),
        ContactFrom::Job { job: ChoiceJob::Reads } => Some("a model for summaries"),
        ContactFrom::Job { job: ChoiceJob::Ears } => Some("a model for listening"),
        ContactFrom::Job { job: ChoiceJob::Voice } => Some("a voice"),
        ContactFrom::Settings => None,
    };
    match wanted {
        Some(wanted) => ContactNote { label: "Ask for another".into(), to: who.sms.clone(), body: format!("Hi {name}, I'd like airband to have {wanted} that isn't on the list: ") },
        // from Settings he says what he wants himself: the message opens empty
        None => ContactNote { label: format!("Text {name}"), to: who.sms.clone(), body: String::new() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_list_he_picks_from_ends_with_a_way_to_ask_for_another_that_names_the_list() {
        let who = airband_core::catalog::contact().expect("the catalogue names someone to write to");
        let desk = Desk::alone("", Arc::new(super::super::tests::Host::default()));
        let mut lists: Vec<ContactFrom> = desk.choice_jobs().into_iter().map(|job| ContactFrom::Job { job }).collect();
        lists.push(ContactFrom::Tools);
        let mut bodies = Vec::new();
        for from in lists {
            let note = note(from).expect("a way to ask");
            assert_eq!((note.label.as_str(), note.to.as_str()), ("Ask for another", who.sms.as_str()), "{from:?}");
            assert!(note.body.starts_with(&format!("Hi {}", who.name)), "{from:?}");
            bodies.push(note.body);
        }
        // each names its own list
        for (body, names) in bodies.iter().zip(["summaries", "listening", "a voice", "a coding agent"]) {
            assert!(body.contains(names), "{body}");
        }
        let settings = note(ContactFrom::Settings).unwrap();
        assert_eq!(settings.label, format!("Text {}", who.name));
        assert_eq!(settings.body, "", "the text from Settings opens with words already in it");
    }

    #[test]
    fn settings_offers_a_text_and_whatsapp_with_the_same_opening_and_an_old_catalogue_only_the_text() {
        let who = airband_core::catalog::contact().expect("the catalogue names someone to write to");
        let both = ways().expect("ways to write");
        assert_eq!(both.text, note(ContactFrom::Settings).unwrap());
        let link = both.whatsapp.expect("the built-in catalogue gives a WhatsApp number");
        assert_eq!(link.label, format!("WhatsApp {}", who.name));
        assert_eq!(Some(link.url.clone()), who.whatsapp_link(&both.text.body));
        assert!(!link.url.contains("text="), "WhatsApp opens with words already in it: {}", link.url);

        let old: Contact = serde_json::from_str(r#"{"id": "d", "name": "Sam", "sms": "+15550100"}"#).unwrap();
        let only = ways_to(&old);
        assert_eq!((only.text.label.as_str(), only.whatsapp), ("Text Sam", None));
    }
}
