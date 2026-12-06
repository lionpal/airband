//! Programs a row names for the tower to run: a terminal a message is typed into, and one that pulls frames out
//! of a video.
use super::*;

/// A terminal a message can be typed into, as its row has it. In `type` and `enter`, `{pane}` is the pane and
/// `{line}` the words; each is one argument, never read by a shell.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct Terminal {
    pub id: String,
    pub program: String,
    #[serde(rename = "type")]
    pub type_line: Vec<String>,
    pub enter: Vec<String>,
}

impl Terminal {
    /// The two runs of the program that type `line` into `pane` and press Enter.
    pub fn runs(&self, pane: &str, line: &str) -> [Vec<String>; 2] {
        let fill = |words: &[String]| words.iter().map(|w| crate::template::word(w, &[("pane", pane), ("line", line)])).collect();
        [fill(&self.type_line), fill(&self.enter)]
    }
}

/// A program that pulls a frame a second out of a video, so an agent has pictures it can look at.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct Frames {
    pub id: String,
    /// What it is called, for telling an agent which program to use.
    pub name: String,
    pub program: String,
    /// The words it is run with: `{video}` the video, `{frames}` how many at most, `{out}` the folder they go in.
    pub args: Vec<String>,
}

impl Frames {
    /// The words to run it with, for this video, this many frames, into this folder.
    pub fn run(&self, video: &str, frames: usize, out: &str) -> Vec<String> {
        let frames = frames.to_string();
        self.args.iter().map(|w| crate::template::filled(w, &[("video", video), ("frames", &frames), ("out", out)])).collect()
    }
}

/// A package manager airband is put on a computer with (`catalog/installers/`): what is pasted in a terminal to
/// install it, and how to ask it for the folder its copy stays reachable at across its updates. Each is one
/// argument, never read by a shell.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct Installer {
    pub id: String,
    /// What it is called, to tell him which copy is used.
    pub name: String,
    /// The words that install airband with it.
    pub install: Vec<String>,
    /// A run of it that prints, alone on its output, the folder that stays airband's own across its updates.
    pub lasting: Vec<String>,
    /// The folder under that one the binary is in.
    pub bin: String,
}

impl Installer {
    /// What is pasted in a terminal to install airband with it.
    pub fn install_line(&self) -> String {
        self.install.join(" ")
    }
}

/// Every package manager this build can install airband with, as its rows list them. None is picked here:
/// a caller takes the one a fact points at (the one whose copy is running), or offers each.
pub fn installers() -> Vec<Installer> {
    current().installers.clone()
}

/// Who makes airband, to write to from the app: what to call him and the number a text message goes to.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct Contact {
    pub id: String,
    pub name: String,
    /// The number a text message to him goes to, in international form (`+` and digits).
    pub sms: String,
    /// The number a WhatsApp message to him goes to, in the same form. None in a catalogue from before there was
    /// one: the app then offers only a text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whatsapp: Option<String>,
}

impl Contact {
    /// The address that opens a WhatsApp chat with him with `body` written in (`https://wa.me/<digits>?text=`),
    /// or nothing when he has no WhatsApp number. WhatsApp opens it where it is installed, its web page where not.
    pub fn whatsapp_link(&self, body: &str) -> Option<String> {
        let digits: String = self.whatsapp.as_deref()?.chars().filter(char::is_ascii_digit).collect();
        if digits.is_empty() {
            return None;
        }
        Some(if body.is_empty() { format!("https://wa.me/{digits}") } else { format!("https://wa.me/{digits}?text={}", crate::encode::address_part(body)) })
    }
}

/// Who makes airband. The catalogue has exactly one (`form::check`).
pub fn contact() -> Option<Contact> {
    match current().contact.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// Every program this build can pull frames out of a video with. A caller tries each until one runs.
pub fn frames_programs() -> Vec<Frames> {
    current().frames.clone()
}

/// The terminal a row by this id describes.
pub fn terminal(id: &str) -> Option<Terminal> {
    current().terminals.iter().find(|t| t.id == id).cloned()
}

#[cfg(test)]
mod frames_tests {
    use super::*;

    #[test]
    fn a_path_holding_a_placeholder_is_put_in_as_it_is() {
        let f = Frames { id: "f".into(), name: "f".into(), program: "p".into(), args: vec!["-i".into(), "{video}".into(), "-frames".into(), "{frames}".into(), "{out}/%04d.jpg".into(), "{other}".into()] };
        assert_eq!(f.run("/v/{out}.mov", 3, "/o"), ["-i", "/v/{out}.mov", "-frames", "3", "/o/%04d.jpg", "{other}"]);
    }
}

#[cfg(test)]
mod contact_tests {
    use super::*;

    #[test]
    fn the_whatsapp_link_takes_the_numbers_digits_and_the_message_encoded() {
        let who = Contact { id: "d".into(), name: "Sam".into(), sms: "+15550100".into(), whatsapp: Some("+1 555-0100".into()) };
        assert_eq!(who.whatsapp_link("Hi Sam, a&b?").as_deref(), Some("https://wa.me/15550100?text=Hi%20Sam%2C%20a%26b%3F"));
        assert_eq!(who.whatsapp_link("").as_deref(), Some("https://wa.me/15550100"));
    }

    #[test]
    fn a_contact_row_from_before_whatsapp_reads_and_has_no_link() {
        let who: Contact = serde_json::from_str(r#"{"id": "d", "name": "Sam", "sms": "+15550100"}"#).unwrap();
        assert_eq!(who.whatsapp, None);
        assert_eq!(who.whatsapp_link("Hi"), None);
        // and it is still a catalogue's one well-formed contact
        let mut c = super::super::read(super::super::BUILT_IN).unwrap();
        c.contact = vec![who.clone()];
        assert_eq!(super::super::form::check(&c), Ok(()));
        c.contact = vec![Contact { whatsapp: Some("555".into()), ..who }];
        assert!(super::super::form::check(&c).is_err(), "a WhatsApp number in another form");
        // the built-in catalogue has one
        assert!(contact().and_then(|w| w.whatsapp_link("")).is_some());
    }
}
