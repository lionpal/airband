//! Files between his agents, as a desktop draws them: the line in his chat that says who sent what to whom (a
//! secret one marked), and the card that asks him to let one secret file go, with what it names in rows. The
//! records come from the tower on the line itself (`Message::transfer`, `Message::secret_send`); the words are
//! made here, once, for every host. Allow and Deny on the card are the request for leave's own.
use super::*;
use airband_core::peer::files::{FileKind, PeerTransfer, SecretSend};

/// The line for files that went between agents.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskTransfer {
    /// Who sent what to whom, in a sentence: "shop one on mac sent build.log and a secret file to web one on pc."
    pub line: String,
    /// The agent that sent them, and the one they went to: "shop one on mac".
    pub from: String,
    pub to: String,
    /// It is the answer to a task, carried back to the agent that asked.
    pub answer: bool,
    /// Some file among them is from where his secrets live.
    pub secret: bool,
    pub files: Vec<DeskTransferFile>,
}

/// One file of a [`DeskTransfer`].
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskTransferFile {
    pub name: String,
    /// How large it is, in words: "12 KB".
    pub size: String,
    pub kind: FileKind,
    pub secret: bool,
    /// The mark drawn beside a secret one ("Secret"); empty for any other.
    pub mark: String,
    /// The file as a screen reader says it: "build.log, 12 KB", "env, 1 KB, a secret file".
    pub spoken: String,
}

/// One row of the card for a secret file: what it names, and its value.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskRow {
    pub label: String,
    pub value: String,
}

/// The card that asks him to let one secret file go to another agent.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskSecretSend {
    /// "Send a secret file?"
    pub title: String,
    /// The file, from, to, reason and the start of its fingerprint, in that order.
    pub rows: Vec<DeskRow>,
    /// What his Allow does, and nothing more: "Allow sends this file once, as it is now, to web one on pc. No
    /// agent or other computer can allow it for you."
    pub note: String,
    /// When the card is over and nothing is sent, in milliseconds since 1970, for the host to say in its own
    /// clock after [`DeskSecretSend::over_at`].
    pub expires: u64,
    /// "Over at", before that time.
    pub over_at: String,
}

/// An agent on a computer, in words.
fn party(p: &airband_core::radio::PeerParty) -> String {
    if p.computer.is_empty() { p.agent.clone() } else { format!("{} on {}", p.agent, p.computer) }
}

/// A size in words.
fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1024 * 1024 * 1024 => format!("{:.1} GB", b as f64 / 1_073_741_824.0),
        b if b >= 1024 * 1024 => format!("{:.1} MB", b as f64 / 1_048_576.0),
        b => format!("{} KB", b.div_ceil(1024).max(1)),
    }
}

/// The words for a line of files that went between agents.
#[uniffi::export]
pub fn transfer_shown(transfer: PeerTransfer) -> DeskTransfer {
    let files: Vec<DeskTransferFile> = transfer
        .files
        .iter()
        .map(|f| {
            let size = size(f.bytes);
            let spoken = if f.secret { format!("{}, {size}, a secret file", f.name) } else { format!("{}, {size}", f.name) };
            DeskTransferFile { name: f.name.clone(), size, kind: f.kind, secret: f.secret, mark: if f.secret { "Secret".into() } else { String::new() }, spoken }
        })
        .collect();
    let named: Vec<String> = transfer.files.iter().map(|f| if f.secret { format!("the secret file {}", f.name) } else { f.name.clone() }).collect();
    let what = match named.as_slice() {
        [] => "nothing".to_string(),
        [one] => one.clone(),
        [first @ .., last] if named.len() <= 3 => format!("{} and {last}", first.join(", ")),
        _ => format!("{} files", named.len()),
    };
    let (from, to) = (party(&transfer.from), party(&transfer.to));
    let line = if transfer.answer { format!("{from} answered {to} with {what}.") } else { format!("{from} sent {what} to {to}.") };
    DeskTransfer { line, from, to, answer: transfer.answer, secret: transfer.files.iter().any(|f| f.secret), files }
}

/// The words for the card that asks him to let one secret file go.
#[uniffi::export]
pub fn secret_send_shown(card: SecretSend) -> DeskSecretSend {
    let to = party(&card.to);
    let rows = vec![
        DeskRow { label: "File".into(), value: format!("{} ({})", card.file, size(card.bytes)) },
        DeskRow { label: "From".into(), value: party(&card.from) },
        DeskRow { label: "To".into(), value: to.clone() },
        DeskRow { label: "Reason".into(), value: card.reason.clone() },
        DeskRow { label: "Fingerprint".into(), value: card.sha256.chars().take(12).collect() },
    ];
    let note = format!("Allow sends this file once, as it is now, to {to}. No agent or other computer can allow it for you.");
    DeskSecretSend { title: "Send a secret file?".into(), rows, note, expires: card.expires, over_at: "Over at".into() }
}

#[uniffi::export]
impl Desk {
    /// The files a line between agents carried, as a desktop draws them: nothing for any other line.
    pub fn transfer(&self, message: String) -> Option<DeskTransfer> {
        self.wire_line(&message, |m| m.transfer.clone()).map(transfer_shown)
    }
    /// The card for a secret file that this line is: nothing for any other line.
    pub fn secret_send(&self, message: String) -> Option<DeskSecretSend> {
        self.wire_line(&message, |m| m.secret_send.clone()).map(secret_send_shown)
    }
}

impl Desk {
    /// Something of a line as its computer sent it, from the lines each computer's connection keeps.
    fn wire_line<T>(&self, id: &str, of: impl Fn(&airband_core::radio::Message) -> Option<T>) -> Option<T> {
        let radios: Vec<Arc<Radio>> = self.shared.state.lock().unwrap().computers.iter().map(|c| c.radio.clone()).collect();
        radios.iter().find_map(|r| r.store.saved.lock().unwrap().history.iter().find(|m| m.id.as_str() == id).and_then(&of))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::peer::files::TransferFile;
    use airband_core::radio::PeerParty;

    fn at(computer: &str, agent: &str) -> PeerParty {
        PeerParty { computer: computer.into(), agent: agent.into() }
    }

    #[test]
    fn a_line_says_who_sent_what_to_whom_and_marks_a_secret() {
        let file = |name: &str, bytes: u64, secret: bool| TransferFile { name: name.into(), bytes, kind: FileKind::File, secret };
        let shown = transfer_shown(PeerTransfer { from: at("mac", "shop one"), to: at("pc", "web one"), files: vec![file("build.log", 12_000, false), file("env", 40, true)], answer: false });
        assert_eq!(shown.line, "shop one on mac sent build.log and the secret file env to web one on pc.");
        assert!(shown.secret);
        assert_eq!((shown.files[0].size.as_str(), shown.files[0].mark.as_str()), ("12 KB", ""));
        assert_eq!((shown.files[1].mark.as_str(), shown.files[1].spoken.as_str()), ("Secret", "env, 1 KB, a secret file"));
        let back = transfer_shown(PeerTransfer { from: at("pc", "web one"), to: at("mac", "shop one"), files: (0..5).map(|i| file(&format!("f{i}"), 1, false)).collect(), answer: true });
        assert_eq!(back.line, "web one on pc answered shop one on mac with 5 files.");
        assert!(!back.secret);
    }

    #[test]
    fn the_card_names_the_file_who_sends_it_where_it_goes_and_why() {
        let card = SecretSend { approval: "ap".into(), file: "env".into(), bytes: 2_500_000, sha256: "0123456789abcdef".into(), from: at("mac", "shop one"), to: at("pc", "web one"), reason: "the deploy needs the key".into(), expires: 99 };
        let shown = secret_send_shown(card);
        let rows: Vec<(&str, &str)> = shown.rows.iter().map(|r| (r.label.as_str(), r.value.as_str())).collect();
        assert_eq!(rows, vec![("File", "env (2.4 MB)"), ("From", "shop one on mac"), ("To", "web one on pc"), ("Reason", "the deploy needs the key"), ("Fingerprint", "0123456789ab")]);
        assert_eq!(shown.title, "Send a secret file?");
        assert!(shown.note.contains("once") && shown.note.contains("web one on pc") && shown.note.contains("No agent or other computer"));
        assert_eq!(shown.expires, 99);
    }
}
