//! What he copied, offered with one tap and sent with his next message: a link he copied elsewhere goes along
//! with what he says, without the keyboard. The host only says whether its clipboard holds text and under which
//! change count, and hands over the text once he taps; whether to offer it, what is attached and how it joins
//! his words are here. Kept on the phone in `paste.json`, so what he attached is still there if the app closes.
use super::*;

/// The most of what he pasted that goes, in characters: a link, an error, a few paragraphs go whole, and a
/// whole file pasted by mistake does not fill his agent's turn. What is cut is said ([`DeskPasted::cut`]).
pub(crate) const PASTE_MOST: usize = 4_000;
/// What he is told when what he pasted was longer than goes.
const CUT: &str = "That was long, so only its first 4,000 characters go.";
/// The most of its first line shown on the chip, in characters.
const SHOWN_MOST: usize = 60;

/// What `paste.json` holds (`airband.kept.paste/1`).
#[derive(Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Pasted {
    /// What he pasted and has not sent yet, at most [`PASTE_MOST`] characters.
    #[serde(default)]
    text: Option<String>,
    /// It was longer, and only its start is kept.
    #[serde(default)]
    cut: bool,
    /// The change count of the clipboard he last pasted or put aside: it is not offered again until the
    /// clipboard changes.
    #[serde(default)]
    handled: Option<i64>,
}
impl airband_core::schema::Versioned for Pasted {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.paste", oldest: 1, newest: 1 };
}
impl airband_io::kept::Keepable for Pasted {}

impl crate::kept::Rejoin for Pasted {
    /// What he pasted or put aside since is the newer; what the file holds stays where nothing changed since.
    fn rejoin(&mut self, since: Pasted) {
        if since.text.is_some() {
            (self.text, self.cut) = (since.text, since.cut);
        }
        if since.handled.is_some() {
            self.handled = since.handled;
        }
    }
}

/// What he pasted, as this device keeps it, and what the clipboard holds now.
#[derive(Default)]
pub(super) struct KeptPaste {
    now: Pasted,
    /// The clipboard's change count while it holds text, as the host last said; nothing while it holds none.
    clipboard: Option<i64>,
    /// `paste.json`. Its `opened` is what he is to be told about it when the desk opens: it could not be read.
    pub(super) file: crate::kept::File<Pasted>,
}

impl KeptPaste {
    pub(super) fn open(dir: &str) -> KeptPaste {
        let (now, file) = crate::kept::File::open(dir, "paste.json", "What you pasted", "What you pasted is not kept if the app closes.");
        KeptPaste { now, clipboard: None, file }
    }
    /// What he pasted and has not sent yet.
    pub(super) fn text(&self) -> Option<&str> {
        self.now.text.as_deref()
    }
    /// The way to paste is offered: the clipboard holds text he has not pasted or put aside.
    fn offered(&self) -> bool {
        self.clipboard.is_some_and(|c| self.now.handled != Some(c))
    }
    fn change(&mut self, to: impl FnOnce(&mut Pasted)) -> Option<crate::kept::Save> {
        self.file.again(&mut self.now);
        let before = self.now.clone();
        to(&mut self.now);
        (self.now != before).then(|| self.file.save(&self.now))
    }
    /// He pasted `text` from the clipboard as it was at `change`: it is attached in place of anything pasted
    /// before, cut to [`PASTE_MOST`]. Nothing is attached when it is only space.
    fn paste(&mut self, text: &str, change: i64) -> Option<crate::kept::Save> {
        let text = text.trim();
        let cut = text.chars().count() > PASTE_MOST;
        let kept: String = text.chars().take(PASTE_MOST).collect();
        self.change(|p| {
            p.handled = Some(change);
            if !kept.is_empty() {
                (p.text, p.cut) = (Some(kept), cut);
            }
        })
    }
    /// He put the clipboard as it was at `change` aside: it is not offered again until it changes.
    fn put_aside(&mut self, change: i64) -> Option<crate::kept::Save> {
        self.change(|p| p.handled = Some(change))
    }
    /// What he pasted is let go: he took it off, or it went with a message.
    pub(super) fn clear(&mut self) -> Option<crate::kept::Save> {
        self.change(|p| (p.text, p.cut) = (None, false))
    }
}

/// What he pasted, on its chip by the box.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskPasted {
    /// What the chip shows: a link's host, otherwise the start of its first line.
    pub shown: String,
    /// It is a link.
    pub link: bool,
    /// It was longer than goes: only its first [`PASTE_MOST`] characters are sent.
    pub cut: bool,
    /// How many characters go.
    pub length: u32,
}

/// What he pasted and his words, as one message: his words, a blank line, then what he pasted, so a link is a
/// line of its own. What he pasted alone, with no words.
pub(super) fn joined(words: &str, pasted: Option<&str>) -> String {
    match pasted {
        Some(p) if !words.is_empty() => format!("{words}\n\n{p}"),
        Some(p) => p.to_string(),
        None => words.to_string(),
    }
}

/// The chip for what he pasted.
fn shown(text: &str, cut: bool) -> DeskPasted {
    let length = text.chars().count() as u32;
    // one line that reads as a link with a host is shown by its host
    let host = (!text.contains(char::is_whitespace)).then(|| url::Url::parse(text).ok()).flatten().and_then(|u| u.host_str().map(str::to_string));
    match host {
        Some(host) => DeskPasted { shown: host, link: true, cut, length },
        None => {
            let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
            let mut shown: String = first.chars().take(SHOWN_MOST).collect();
            if first.chars().count() > SHOWN_MOST {
                shown.push('\u{2026}');
            }
            DeskPasted { shown, link: false, cut, length }
        }
    }
}

impl State {
    /// What he pasted, for its chip. Nothing when he pasted nothing.
    pub(super) fn pasted(&self) -> Option<DeskPasted> {
        self.paste.text().map(|t| shown(t, self.paste.now.cut))
    }
    /// The way to paste is offered.
    pub(super) fn paste_offered(&self) -> bool {
        self.paste.offered()
    }
}

#[uniffi::export]
impl Desk {
    /// What the clipboard holds now, as the host can tell without reading it: its change count, and whether it
    /// holds text or a link. Told as the app comes forward and whenever the clipboard changes.
    pub fn clipboard(&self, change: i64, has_text: bool) {
        let changed = {
            let mut state = self.shared.state.lock().unwrap();
            let now = has_text.then_some(change);
            let was = std::mem::replace(&mut state.paste.clipboard, now);
            was != now
        };
        if changed {
            self.shared.host.changed();
        }
    }
    /// He tapped to paste: `text` is what the clipboard held at `change`. It goes with the next thing he says or
    /// types, to whoever that goes to, and the way to paste goes until the clipboard changes.
    pub fn paste(&self, text: String, change: i64) {
        let (save, cut) = {
            let mut state = self.shared.state.lock().unwrap();
            let save = state.paste.paste(&text, change);
            (save, state.paste.now.cut && state.paste.text().is_some())
        };
        if cut {
            self.shared.host.note(CUT.into());
        }
        self.paste_saved(save);
    }
    /// He put the clipboard as it is at `change` aside: the way to paste goes until it changes.
    pub fn put_paste_aside(&self, change: i64) {
        let save = self.shared.state.lock().unwrap().paste.put_aside(change);
        self.paste_saved(save);
    }
    /// He took what he pasted off: it does not go.
    pub fn unpaste(&self) {
        let save = self.shared.state.lock().unwrap().paste.clear();
        self.paste_saved(save);
    }
}

impl Desk {
    fn paste_saved(&self, save: Option<crate::kept::Save>) {
        if let Some(lost) = save.and_then(crate::kept::Save::write) {
            self.shared.host.note(lost);
        }
        self.shared.host.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn his_words_come_first_then_a_blank_line_then_what_he_pasted_and_what_he_pasted_alone_is_the_message() {
        assert_eq!(joined("have a look", Some("https://example.com/a")), "have a look\n\nhttps://example.com/a");
        assert_eq!(joined("", Some("https://example.com/a")), "https://example.com/a");
        assert_eq!(joined("just words", None), "just words");
    }

    #[test]
    fn a_link_shows_its_host_and_anything_else_the_start_of_its_first_line() {
        let link = shown("https://www.example.com/some/long/path?q=1", false);
        assert_eq!((link.shown.as_str(), link.link), ("www.example.com", true));
        let words = shown("\nfirst line here\nsecond", false);
        assert_eq!((words.shown.as_str(), words.link), ("first line here", false));
        let long = shown(&"a".repeat(100), false);
        assert_eq!(long.shown.chars().count(), SHOWN_MOST + 1);
        // words with a colon are not a link
        assert!(!shown("note: look at this", false).link);
    }

    #[test]
    fn the_way_to_paste_is_offered_until_he_pastes_or_puts_that_clipboard_aside() {
        let mut kept = KeptPaste::default();
        assert!(!kept.offered(), "offered with nothing on the clipboard");
        kept.clipboard = Some(7);
        assert!(kept.offered());
        kept.paste("https://example.com", 7);
        assert!(!kept.offered(), "offered again after he pasted it");
        assert_eq!(kept.text(), Some("https://example.com"));
        // copied something new: offered again
        kept.clipboard = Some(8);
        assert!(kept.offered());
        kept.put_aside(8);
        assert!(!kept.offered());
        assert_eq!(kept.text(), Some("https://example.com"), "putting the clipboard aside took off what he pasted");
        kept.clear();
        assert_eq!(kept.text(), None);
    }

    #[test]
    fn what_he_pastes_is_cut_to_the_most_that_goes_and_says_so() {
        let mut kept = KeptPaste::default();
        kept.paste(&"x".repeat(PASTE_MOST + 50), 1);
        assert_eq!(kept.text().unwrap().chars().count(), PASTE_MOST);
        assert!(kept.now.cut);
        kept.paste("short", 2);
        assert!(!kept.now.cut);
        // what he is told says the most that goes
        assert!(CUT.contains(&format!("{},{:03}", PASTE_MOST / 1000, PASTE_MOST % 1000)), "{CUT}");
        // only space attaches nothing, and leaves what was there
        kept.paste("   \n ", 3);
        assert_eq!(kept.text(), Some("short"));
    }
}
