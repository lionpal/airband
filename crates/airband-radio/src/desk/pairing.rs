//! Pairing, as the host keeps it: the links are secrets the host keeps where its system keeps them, and
//! everything about them is decided here. Whether what he gave is a link, whether it is new, whether the kept
//! ones could be read (until they have been, nothing is written over them), what he is told, and what the host
//! is to keep.
use super::*;

/// What he is told when the kept pairing links cannot be read yet (the device has not been unlocked since it
/// started). A PC has no such lock: they are read again as the app opens again.
pub(super) fn links_unread(on: DeviceKind) -> String {
    match on {
        DeviceKind::Pc => "Can\u{2019}t read your pairings. Open airband again.".into(),
        _ => format!("Can\u{2019}t read your pairings yet. Unlock {}.", on.your()),
    }
}
/// What he is told when what he gave is not a pairing link.
pub(super) const NOT_A_LINK: &str = "That is not a pairing link. Run airband pair on your computer.";
/// What he is told when the host could not keep the links.
pub(crate) fn not_kept(on: DeviceKind) -> String {
    format!("Couldn\u{2019}t save your pairings on {}.", on.this())
}

/// What the host found where it keeps the pairing links.
#[derive(Clone, PartialEq, Eq, uniffi::Enum)]
pub enum KeptLinks {
    Found { links: Vec<String> },
    /// None are kept: none were ever paired, or all were forgotten.
    Nothing,
    /// They could not be read: nothing is connected and nothing is written over them.
    Unread,
}

/// What the host does after a change to the pairings.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct LinksNow {
    /// The links to keep, in place of what is kept. Nothing when what is kept stays as it is.
    pub keep: Option<Vec<String>>,
    /// What he is told, when anything.
    pub told: Option<String>,
    /// What he is told when the host could not keep `keep`.
    pub not_kept: String,
}

// a link is a secret: what is shown of these says how many, never which
impl std::fmt::Debug for KeptLinks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KeptLinks::Found { links } => write!(f, "Found({} links)", links.len()),
            KeptLinks::Nothing => write!(f, "Nothing"),
            KeptLinks::Unread => write!(f, "Unread"),
        }
    }
}

impl std::fmt::Debug for LinksNow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinksNow").field("keep", &self.keep.as_ref().map(Vec::len)).field("told", &self.told).finish()
    }
}

impl LinksNow {
    fn told(why: impl Into<String>, on: DeviceKind) -> LinksNow {
        LinksNow { keep: None, told: Some(why.into()), not_kept: not_kept(on) }
    }
    fn nothing(on: DeviceKind) -> LinksNow {
        LinksNow { keep: None, told: None, not_kept: not_kept(on) }
    }
    fn keep(paired: PairedLinks, on: DeviceKind) -> LinksNow {
        LinksNow { keep: Some(paired.links), told: paired.unread, not_kept: not_kept(on) }
    }
}

#[uniffi::export]
impl Desk {
    /// What the host found where it keeps the pairing links: as the app opens, and again once the phone is
    /// unlocked when they could not be read before. Once read, they are not read again.
    pub fn links_read(&self, kept: KeptLinks) -> LinksNow {
        let on = self.shared.chooser.kind();
        let links = {
            let mut state = self.shared.state.lock().unwrap();
            if state.links_read {
                return LinksNow::nothing(on);
            }
            let links = match kept {
                KeptLinks::Unread => return LinksNow::told(links_unread(on), on),
                KeptLinks::Nothing => Vec::new(),
                KeptLinks::Found { links } => links,
            };
            state.links_read = true;
            links
        };
        LinksNow::keep(self.set_links(links), on)
    }

    /// He gave a pairing link: scanned, opened from Messages or Mail, or pasted. Each computer has its own;
    /// pairing another adds it.
    pub fn pair(&self, link: String) -> LinksNow {
        let on = self.shared.chooser.kind();
        let link = link.trim().to_string();
        // an invitation from a client he already has: joining starts, and the screens show it
        if airband_core::join::is_code(&link) {
            return match self.join_code(&link, false) {
                Ok(_) => LinksNow::nothing(on),
                Err(why) => LinksNow::told(why, on),
            };
        }
        let Some(link) = airband_core::pairing::Pairing::canonical(&link) else {
            return LinksNow::told(NOT_A_LINK, on);
        };
        let links = {
            let state = self.shared.state.lock().unwrap();
            if !state.links_read {
                return LinksNow::told(links_unread(on), on);
            }
            let mut links: Vec<String> = state.computers.iter().filter_map(|c| c.origin.link().map(String::from)).collect();
            if links.contains(&link) {
                return LinksNow::nothing(on);
            }
            links.push(link);
            links
        };
        LinksNow::keep(self.set_links(links), on)
    }

    /// He forgot one computer, by its id: the others stay paired. One not paired by a link (the demo's) is
    /// left as it is.
    pub fn forget(&self, computer: String) -> LinksNow {
        let on = self.shared.chooser.kind();
        let links = {
            let state = self.shared.state.lock().unwrap();
            if !state.links_read {
                return LinksNow::told(links_unread(on), on);
            }
            if !state.computers.iter().any(|c| c.id() == computer && c.origin.link().is_some()) {
                return LinksNow::nothing(on);
            }
            state.computers.iter().filter(|c| c.id() != computer).filter_map(|c| c.origin.link().map(String::from)).collect()
        };
        LinksNow::keep(self.set_links(links), on)
    }

    /// He forgot every computer.
    pub fn forget_all(&self) -> LinksNow {
        let on = self.shared.chooser.kind();
        if !self.shared.state.lock().unwrap().links_read {
            return LinksNow::told(links_unread(on), on);
        }
        LinksNow::keep(self.set_links(Vec::new()), on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SilentDeskHost;
    impl DeskHost for SilentDeskHost {
        fn vault(&self) -> Arc<dyn crate::Vault> { Arc::new(crate::vault::Memory::default()) }
        fn play(&self, _: u32, _: Vec<u8>, _: bool) -> Option<String> { None }
        fn record_start(&self, _: u32) -> bool { false }
        fn record_read(&self) -> Vec<u8> { Vec::new() }
        fn record_stop(&self) {}
        fn changed(&self) {}
        fn status(&self, _: RadioStatus) {}
        fn note(&self, _: String, _: NoteLevel) {}
        fn hearing(&self, _: String) {}
        fn words(&self, _: String, _: Vec<u32>, _: Vec<u32>) {}
        fn watching(&self) -> bool { false }
        fn device(&self) -> HostDevice { HostDevice::default() }
        fn run_model(&self, _: String, _: String, _: ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> { None }
    }

    #[test]
    fn camera_web_pairing_link_canonicalizes_and_deduplicates() {
        let host: Arc<dyn DeskHost> = Arc::new(SilentDeskHost);
        let desk = Desk::open(String::new(), host);
        let _ = desk.links_read(KeptLinks::Nothing);
        let secret = "ab".repeat(32);
        let web = format!("https://airband.dev/pair#schema=airband.pair%2F1&relay=https%3A%2F%2Frelay.example&secret={secret}&name=Studio+Mac");
        let scheme = format!("airband://pair?schema=airband.pair%2F1&relay=https%3A%2F%2Frelay.example&secret={secret}&name=Studio+Mac");
        let first = desk.pair(web);
        assert!(first.told.is_none());
        assert_eq!(first.keep, Some(vec![scheme.clone()]));
        let duplicate = desk.pair(scheme);
        assert!(duplicate.told.is_none() && duplicate.keep.is_none(), "canonical link must deduplicate against camera web link");
    }
}
