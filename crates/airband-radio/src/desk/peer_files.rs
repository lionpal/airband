//! Files between his agents, as a desktop draws them: the line in his chat that says who sent what to whom (a
//! secret one marked), and the card that asks him to let one secret file go, with what it names in rows. The
//! records come from the tower on the line itself (`Message::transfer`, `Message::secret_send`); the words are
//! made here, once, for every host. Allow and Deny on the card are the request for leave's own.
use super::*;
use airband_core::peer::files::{FileKind, PeerTransfer, SecretSend};

/// The line for files that went between agents.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskTransfer {
    /// Who sent what to whom, in a sentence: "shop one on mac sent build.log to web one on pc.", or of a secret
    /// transfer only how many: "shop one on mac sent 2 files, secret, to web one on pc."
    pub line: String,
    /// The agent that sent them, and the one they went to: "shop one on mac".
    pub from: String,
    pub to: String,
    /// It is the answer to a task, carried back to the agent that asked.
    pub answer: bool,
    /// It was a secret transfer, which he allowed on his phone: no file is named, sized or shown.
    pub secret: bool,
    /// How many files went: "2 files, secret" for a secret transfer, "3 files" otherwise.
    pub count: String,
    /// The mark drawn beside a secret transfer ("Secret"); empty for any other.
    pub mark: String,
    /// Each file of a transfer that was not secret; none of a secret one.
    pub files: Vec<DeskTransferFile>,
}

/// One file of a [`DeskTransfer`] that was not secret.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskTransferFile {
    pub name: String,
    /// How large it is, in words: "12 KB".
    pub size: String,
    pub kind: FileKind,
    /// The file as a screen reader says it: "build.log, 12 KB".
    pub spoken: String,
}

/// One row of the card for a secret transfer: what it names, and its value.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskRow {
    pub label: String,
    pub value: String,
}

/// One file the card for a secret transfer names: only the card names them, so he knows what he allows.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskSecretFile {
    pub name: String,
    pub size: String,
    /// The start of the SHA-256 of its bytes: "9f86d081884c".
    pub fingerprint: String,
    /// The file as a screen reader says it: "env, 1 KB, fingerprint 9f86 d081 884c".
    pub spoken: String,
}

/// The card that asks him to let one secret transfer go to another agent.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskSecretSend {
    /// "Send a secret file?", "Send 2 secret files?"
    pub title: String,
    /// The files, in order.
    pub files: Vec<DeskSecretFile>,
    /// From, To, Reason, and Marked when the agent marked them secret itself, in that order.
    pub rows: Vec<DeskRow>,
    /// What his Allow does, and nothing more: "Allow sends these files once, as they are now, to web one on pc.
    /// No agent or other computer can allow it for you."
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

fn files_word(n: u32) -> String {
    if n == 1 { "1 file".into() } else { format!("{n} files") }
}

/// The words for a line of files that went between agents. Of a secret transfer, only how many.
#[uniffi::export]
pub fn transfer_shown(transfer: PeerTransfer) -> DeskTransfer {
    let (from, to) = (party(&transfer.from), party(&transfer.to));
    let count = if transfer.secret { format!("{}, secret", files_word(transfer.count)) } else { files_word(transfer.count) };
    let files: Vec<DeskTransferFile> = if transfer.secret {
        Vec::new()
    } else {
        transfer.files.iter().map(|f| DeskTransferFile { name: f.name.clone(), size: size(f.bytes), kind: f.kind, spoken: format!("{}, {}", f.name, size(f.bytes)) }).collect()
    };
    let what = match files.as_slice() {
        _ if transfer.secret => count.clone(),
        [] => count.clone(),
        [one] => one.name.clone(),
        [first @ .., last] if files.len() <= 3 => format!("{} and {}", first.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", "), last.name),
        _ => count.clone(),
    };
    let line = match (transfer.answer, transfer.secret) {
        (true, _) => format!("{from} answered {to} with {what}."),
        (false, true) => format!("{from} sent {what}, to {to}."),
        (false, false) => format!("{from} sent {what} to {to}."),
    };
    DeskTransfer { line, from, to, answer: transfer.answer, secret: transfer.secret, count, mark: if transfer.secret { "Secret".into() } else { String::new() }, files }
}

/// The words for the card that asks him to let one secret transfer go.
#[uniffi::export]
pub fn secret_send_shown(card: SecretSend) -> DeskSecretSend {
    let to = party(&card.to);
    let files: Vec<DeskSecretFile> = card
        .files
        .iter()
        .map(|f| {
            let fingerprint: String = f.sha256.chars().take(12).collect();
            let grouped = fingerprint.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ");
            DeskSecretFile { name: f.name.clone(), size: size(f.bytes), spoken: format!("{}, {}, fingerprint {grouped}", f.name, size(f.bytes)), fingerprint }
        })
        .collect();
    let mut rows = vec![DeskRow { label: "From".into(), value: party(&card.from) }, DeskRow { label: "To".into(), value: to.clone() }, DeskRow { label: "Reason".into(), value: card.reason.clone() }];
    if card.marked {
        rows.push(DeskRow { label: "Marked".into(), value: "Secret by the agent that sends them".into() });
    }
    let (title, these) = match files.len() {
        1 => ("Send a secret file?".to_string(), "this file"),
        n => (format!("Send {n} secret files?"), "these files"),
    };
    let note = format!("Allow sends {these} once, as they are now, to {to}. No agent or other computer can allow it for you.");
    DeskSecretSend { title, files, rows, note, expires: card.expires, over_at: "Over at".into() }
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
    use airband_core::peer::files::{SecretFile, TransferFile};
    use airband_core::radio::PeerParty;

    fn at(computer: &str, agent: &str) -> PeerParty {
        PeerParty { computer: computer.into(), agent: agent.into() }
    }

    #[test]
    fn a_line_says_who_sent_what_to_whom_and_of_a_secret_transfer_only_how_many() {
        let file = |name: &str, bytes: u64| TransferFile { name: name.into(), bytes, kind: FileKind::File };
        let shown = transfer_shown(PeerTransfer { from: at("mac", "shop one"), to: at("pc", "web one"), count: 2, files: vec![file("build.log", 12_000), file("notes.txt", 40)], secret: false, answer: false });
        assert_eq!(shown.line, "shop one on mac sent build.log and notes.txt to web one on pc.");
        assert_eq!((shown.secret, shown.mark.as_str(), shown.count.as_str()), (false, "", "2 files"));
        assert_eq!((shown.files[0].size.as_str(), shown.files[0].spoken.as_str()), ("12 KB", "build.log, 12 KB"));
        let back = transfer_shown(PeerTransfer { from: at("pc", "web one"), to: at("mac", "shop one"), count: 5, files: (0..5).map(|i| file(&format!("f{i}"), 1)).collect(), secret: false, answer: true });
        assert_eq!(back.line, "web one on pc answered shop one on mac with 5 files.");
        // secret: the count alone, whatever the record carried
        let hidden = transfer_shown(PeerTransfer { from: at("mac", "shop one"), to: at("pc", "web one"), count: 2, files: vec![file("env", 40)], secret: true, answer: false });
        assert_eq!(hidden.line, "shop one on mac sent 2 files, secret, to web one on pc.");
        assert_eq!((hidden.count.as_str(), hidden.mark.as_str()), ("2 files, secret", "Secret"));
        assert!(hidden.files.is_empty() && !hidden.line.contains("env"));
        let one = transfer_shown(PeerTransfer { from: at("pc", "web one"), to: at("mac", "shop one"), count: 1, files: Vec::new(), secret: true, answer: true });
        assert_eq!(one.line, "web one on pc answered shop one on mac with 1 file, secret.");
    }

    #[test]
    fn the_card_names_each_file_who_sends_them_where_they_go_and_why() {
        let card = SecretSend { approval: "ap".into(), files: vec![SecretFile { name: "env".into(), bytes: 2_500_000, sha256: "0123456789abcdef".into() }], marked: false, from: at("mac", "shop one"), to: at("pc", "web one"), reason: "the deploy needs the key".into(), expires: 99 };
        let shown = secret_send_shown(card.clone());
        assert_eq!(shown.title, "Send a secret file?");
        assert_eq!((shown.files[0].name.as_str(), shown.files[0].size.as_str(), shown.files[0].fingerprint.as_str()), ("env", "2.4 MB", "0123456789ab"));
        assert_eq!(shown.files[0].spoken, "env, 2.4 MB, fingerprint 0123 4567 89ab");
        let rows: Vec<(&str, &str)> = shown.rows.iter().map(|r| (r.label.as_str(), r.value.as_str())).collect();
        assert_eq!(rows, vec![("From", "shop one on mac"), ("To", "web one on pc"), ("Reason", "the deploy needs the key")]);
        assert!(shown.note.contains("once") && shown.note.contains("web one on pc") && shown.note.contains("No agent or other computer"));
        assert_eq!(shown.expires, 99);
        let two = secret_send_shown(SecretSend { files: vec![card.files[0].clone(), SecretFile { name: "keys.json".into(), bytes: 10, sha256: "ff".into() }], marked: true, ..card });
        assert_eq!((two.title.as_str(), two.files.len()), ("Send 2 secret files?", 2));
        assert_eq!(two.rows.last().map(|r| r.label.as_str()), Some("Marked"));
        assert!(two.note.starts_with("Allow sends these files once"));
    }
}
