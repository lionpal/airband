//! What the radio keeps on the device across restarts: his unsent messages (`outbox.json`), and the recent chat
//! and its place in the feed (`radio.json`), in a folder the host app provides ([`on_disk`]); and beside them the
//! pictures it has fetched.
use super::*;

mod on_disk;
use on_disk::{Chat, Outbox};

/// A typed message that has not got through after this long is dropped and he is told. An instruction that
/// arrives hours late, after things have moved on, is worse than one that never arrives.
pub(crate) const OUTBOX_EXPIRY_MS: u64 = 30 * 60 * 1000;
/// Something his computer has taken and has not said what came of in this long is not delivered: it answers what
/// he says in a second or two, and in a minute when a model has to work out who it is for.
pub(crate) const UNSETTLED_FOR_MS: u64 = 5 * 60 * 1000;
/// Something his computer handed to an agent's tool is asked after this long at most. By then his computer has
/// answered it, and answered it again each time it was asked, with the same answer: the tool has yet to say.
/// What it says still reaches his line in the chat (held at the computer, turned away), which is where the rest
/// of it shows; the phone stops asking, and the line stops showing as on its way.
pub(crate) const HANDED_FOR_MS: u64 = 5 * 60 * 1000;
/// How many chat messages are kept on the device, to show at once when the app opens with no connection.
pub(crate) const HISTORY_KEEP: usize = 300;

/// The chat kept on the device, oldest first, trimmed to its newest messages with each agent's own newest among
/// them ([`airband_core::radio::rules::keep_chat`]): an agent's chat he opens has its last words in it however
/// much the others said since.
///
/// `spared` are the lines fetched around a message he found by searching ([`crate::Radio::around`]), by id: they
/// stay as well, however old, while that message is the one he opened. Each counts as a chat of its own here,
/// as does each of his queued messages while he can still take it back.
pub(crate) fn trim(history: &mut Vec<airband_core::radio::Message>, spared: &std::collections::HashSet<String>) {
    airband_core::radio::rules::keep_chat(history, HISTORY_KEEP, airband_core::radio::rules::EACH_KEEPS, |m| {
        let keep = spared.contains(m.id.as_str()) || (m.his && m.delivery == airband_core::radio::Delivery::Queued);
        let found = keep.then(|| format!("found:{}", m.id));
        m.agent.iter().map(|a| a.as_str().to_string()).chain(m.to_agents.iter().cloned()).chain(found).collect::<Vec<String>>()
    });
}

/// A fetched picture is kept on the device this long.
const PICTURES_KEEP: Duration = Duration::from_secs(14 * 24 * 3600);
/// A video is kept on the device as long as a picture, and the videos kept come to this much at most: past it,
/// the ones kept longest ago go first. One that is wanted again is fetched again from his computer.
pub(crate) const VIDEOS_MOST: u64 = 500 * 1024 * 1024;

/// What survives the app being closed: unsent messages and the recent chat. Kept in two files ([`on_disk`]).
#[derive(Default)]
pub(crate) struct Saved {
    pub(crate) outbox: Vec<Outgoing>,
    pub(crate) history: Vec<airband_core::radio::Message>,
    pub(crate) after: u64,
    /// The tower's change count as of the last feed: what to ask for changes since.
    pub(crate) rev: u64,
    /// This radio's name for itself, made once.
    pub(crate) radio: String,
    /// What the computer last said it is called: known at launch, before it is reached again.
    pub(crate) computer: String,
    /// The identifier of the computer's model as it last said it: known at launch, before it is reached again.
    pub(crate) model: String,
    /// The relay has passed on a request of this phone's for this computer at least once: it knew this phone
    /// then, so its not knowing it later means the pairing was taken away ([`crate::link::LinkError::Forgotten`]).
    pub(crate) relay_knew: bool,
    /// Where the computer last said it can be reached without the relay: tried from the first request after a
    /// launch, alongside the relay, so a phone on its network is answered straight from the start.
    pub(crate) direct: Vec<String>,
    /// Which chat the computer keeps, as it last said (`Feed::log`): another one means the lines kept here are
    /// not its own. Empty until a tower says.
    pub(crate) log: String,
}

/// What it costs him when what he sends (`outbox`), the chat (`chat`) or both could not be kept.
pub(crate) fn lost(outbox: bool, chat: bool) -> &'static str {
    match (outbox, chat) {
        (true, true) => "What you send and the chat are lost if the app closes.",
        (true, false) => "What you send is lost if the app closes.",
        _ => "The chat is lost if the app closes.",
    }
}

impl crate::kept::Rejoin for Saved {
    /// What he said while the file could not be read is still to go, after what was waiting before; the chat
    /// has every line either holds, each in its newer form; the place in the feed is the one this launch
    /// reached once it has had a feed; this radio's name is the one kept before, and the computer's the one
    /// it said last.
    fn rejoin(&mut self, since: Saved) {
        for o in since.outbox {
            if !self.outbox.iter().any(|kept| kept.id == o.id) {
                self.outbox.push(o);
            }
        }
        for m in since.history {
            match self.history.iter_mut().find(|h| h.id == m.id) {
                Some(have) => *have = m,
                None => self.history.push(m),
            }
        }
        self.history.sort_by_key(|m| m.seq);
        crate::store::trim(&mut self.history, &Default::default());
        if since.after > 0 || since.rev > 0 {
            (self.after, self.rev) = (since.after, since.rev);
        }
        if self.radio.is_empty() {
            self.radio = since.radio;
        }
        if !since.computer.is_empty() {
            self.computer = since.computer;
        }
        if !since.model.is_empty() {
            self.model = since.model;
        }
        self.relay_knew |= since.relay_knew;
        if !since.direct.is_empty() {
            self.direct = since.direct;
        }
        if !since.log.is_empty() {
            self.log = since.log;
        }
    }
}

pub(crate) struct Store {
    pub(crate) saved: Arc<Mutex<Saved>>,
    /// The lines kept around a message he found by searching, by id ([`trim`]). Not kept across launches.
    pub(crate) spared: Mutex<std::collections::HashSet<String>>,
    /// Rung each time what is kept changes ([`Store::change`]).
    pub(crate) moved: std::sync::Condvar,
    /// Who is told when what he said could not be kept, once until it can be again.
    host: Option<Arc<dyn RadioHost>>,
    /// The kind of device it is kept on, as its host says: for what he is told when it could not be kept.
    on: DeviceKind,
    /// `radio.json`: the chat.
    chat: Arc<crate::kept::File<Chat>>,
    /// The chat's writer ([`Store::keep_chat_later`]).
    later: Arc<Later>,
    /// `outbox.json`: his unsent words.
    outbox: crate::kept::File<Outbox>,
}

/// What a change left to write once the caller has released its locks: a snapshot of his unsent words, taken
/// with the state locked, when they changed. Each file numbers its saves, so an older snapshot cannot overwrite
/// a newer one. The chat is written after, by its own thread ([`Store::keep_chat_later`]).
#[must_use]
pub(crate) struct PendingSave {
    outbox: Option<crate::kept::Save>,
}

/// Two writes of the chat are this far apart at least.
const CHAT_APART: Duration = Duration::from_secs(1);

/// Where the chat's writer stands.
#[derive(Default)]
struct Later {
    state: Mutex<LaterState>,
    wake: std::sync::Condvar,
}

#[derive(Default)]
struct LaterState {
    /// The chat changed since it was last copied to be written.
    wanted: bool,
    /// The writer's thread runs.
    running: bool,
    /// The store is gone: the writer ends.
    gone: bool,
}

impl Store {
    pub(crate) fn open(data_dir: &str, host: Option<Arc<dyn RadioHost>>) -> Store {
        let on = host.as_ref().map(|h| h.device_kind()).unwrap_or_default();
        let tell = |told: Option<String>| {
            if let (Some(told), Some(host)) = (told, &host) {
                host.told(told);
            }
        };
        // what a save that failed costs him is said for both files at once (`Store::change`)
        let (outbox, mut outbox_file) = crate::kept::File::<Outbox>::open(data_dir, "outbox.json", "What you sent that has not gone yet", "");
        tell(outbox_file.opened.take().map(|d| d.told(on)));
        let mut saved = Saved { outbox: outbox.into_outgoing(), ..Saved::default() };
        // a build before this one asked after what it handed over for as long as the app ran: what it kept
        // that is long since handed over is settled now, so no line of his shows as on its way for hours
        saved.outbox.retain(|o| !o.handed_long_ago(now_ms()));
        // what a build from before kept of his words beside the chat comes over first, so the chat alone is at
        // stake when a line of it cannot be read
        let (before, done, damaged) = on_disk::before(data_dir, on);
        tell(damaged);
        if !before.is_empty() {
            for o in before {
                if !saved.outbox.iter().any(|kept| kept.id == o.id) {
                    saved.outbox.push(o);
                }
            }
            if outbox_file.save_as(Outbox::of(&saved.outbox)).saved() == airband_io::kept::Saved::Kept {
                done.iter().for_each(|f| on_disk::let_go(f));
            }
        }
        let (chat, mut chat_file) = crate::kept::File::<Chat>::open(data_dir, "radio.json", "This computer's chat", "");
        tell(chat_file.opened.take().map(|d| d.told(on)));
        let outbox = std::mem::take(&mut saved.outbox);
        saved = Saved { outbox, ..chat.into_saved() };
        Store { saved: Arc::new(Mutex::new(saved)), spared: Mutex::default(), moved: std::sync::Condvar::new(), host, on, chat: Arc::new(chat_file), outbox: outbox_file, later: Arc::default() }
    }
    /// Where fetched pictures are kept: beside the saved chat, or in the system's temporary folder when the
    /// host keeps nothing.
    pub(crate) fn pictures(&self) -> std::path::PathBuf {
        self.chat.path().and_then(|f| f.parent().map(|d| d.join("pictures"))).unwrap_or_else(|| std::env::temp_dir().join("airband-pictures"))
    }
    /// Drop pictures fetched long ago; one that is wanted again is fetched again. Videos go by the same rule,
    /// and past [`VIDEOS_MOST`] the oldest of them go too.
    pub(crate) fn prune_pictures(&self) {
        airband_io::files::prune_older(&self.pictures(), PICTURES_KEEP);
        airband_io::files::prune_older(&self.videos(), PICTURES_KEEP);
        airband_io::files::prune_older(&self.files(), PICTURES_KEEP);
        self.prune_videos(None);
        self.prune_files(None);
    }
    /// Where videos are kept: those he sent from this phone, and those fetched from his computer to play.
    /// Beside the saved chat, as the pictures are.
    pub(crate) fn videos(&self) -> std::path::PathBuf {
        self.chat.path().and_then(|f| f.parent().map(|d| d.join("videos"))).unwrap_or_else(|| std::env::temp_dir().join("airband-videos"))
    }
    /// The file the video with this id on his computer is kept in on this phone, whether or not it is there.
    pub(crate) fn video(&self, id: &str) -> std::path::PathBuf {
        self.videos().join(format!("{id}.mp4"))
    }
    /// Where the files agents sent him are kept once fetched to open, beside the videos.
    pub(crate) fn files(&self) -> std::path::PathBuf {
        self.chat.path().and_then(|f| f.parent().map(|d| d.join("files"))).unwrap_or_else(|| std::env::temp_dir().join("airband-files"))
    }
    /// The file the one with this id on his computer is kept in on this phone, whether or not it is there: its
    /// id, then its own name (only the last part of it), so what opens it knows its kind.
    pub(crate) fn file(&self, id: &str, name: &str) -> std::path::PathBuf {
        let name = std::path::Path::new(name).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.files().join(format!("{id}-{name}"))
    }
    /// Keep the files to [`VIDEOS_MOST`] as the videos are; `keep` (the one just put there) stays.
    pub(crate) fn prune_files(&self, keep: Option<&std::path::Path>) {
        airband_io::files::prune_beyond(&self.files(), VIDEOS_MOST, keep);
    }
    /// Keep the videos to [`VIDEOS_MOST`], the ones kept longest ago going first; `keep` (the one just put
    /// there) stays whatever its size.
    pub(crate) fn prune_videos(&self, keep: Option<&std::path::Path>) {
        airband_io::files::prune_beyond(&self.videos(), VIDEOS_MOST, keep);
    }
    /// Change what is kept, and keep it. His unsent words are written once the lock is let go, and before this
    /// returns, so what he said is on the phone before anything is done with it. The chat is written by a
    /// thread of its own, a moment later ([`Store::keep_chat_later`]).
    pub(crate) fn change<T>(&self, f: impl FnOnce(&mut Saved) -> T) -> T {
        let (out, save) = self.stage(f);
        self.finish(save);
        out
    }

    pub(crate) fn stage<T>(&self, f: impl FnOnce(&mut Saved) -> T) -> (T, PendingSave) {
        let mut saved = self.saved.lock().unwrap();
        // a file that could not be read as the app opened is read again first: what it holds is joined to
        // what is held
        self.chat.again_as(&mut *saved, |found| found.unwrap_or_default().into_saved());
        self.outbox.again_as(&mut *saved, |found| Saved { outbox: found.unwrap_or_default().into_outgoing(), ..Saved::default() });
        let before = Outbox::of(&saved.outbox);
        let out = f(&mut saved);
        let outbox = Outbox::of(&saved.outbox);
        let outbox_save = (outbox != before).then(|| self.outbox.save_as(outbox));
        (out, PendingSave { outbox: outbox_save })
    }

    pub(crate) fn finish(&self, save: PendingSave) {
        let outbox_saved = save.outbox.map(crate::kept::Save::saved);
        // one word for him for each change, the first time in a row it could not be kept
        let told = outbox_saved.as_ref().and_then(airband_io::kept::Saved::news).map(|why| format!("{} {}", crate::kept::not_kept(why, self.on), lost(true, false)));
        self.moved.notify_all();
        self.keep_chat_later();
        // told once the file is let go: whoever is told may well look at it again
        if let (Some(told), Some(host)) = (told, &self.host) {
            host.told(told);
        }
    }

    /// The chat changed: it is written by a thread of its own, at once when none was written in the last
    /// [`CHAT_APART`], else once that has passed, and then as it is by then. The chat is every line kept of one
    /// computer, and with many agents at work it changes several times a second: written whole each time by
    /// whoever changed it, each change waited for the disk, and so did his finger when the change was his. What
    /// is not written when the app is closed is asked of his computer again: the place in the feed is kept in
    /// the same file as the lines.
    fn keep_chat_later(&self) {
        let mut state = self.later.state.lock().unwrap_or_else(|e| e.into_inner());
        state.wanted = true;
        if state.running {
            self.later.wake.notify_all();
            return;
        }
        state.running = true;
        let (later, saved, chat, host, on) = (self.later.clone(), self.saved.clone(), self.chat.clone(), self.host.clone(), self.on);
        let write = move || loop {
            {
                let mut state = later.state.lock().unwrap_or_else(|e| e.into_inner());
                while !state.wanted && !state.gone {
                    state = later.wake.wait(state).unwrap_or_else(|e| e.into_inner());
                }
                if state.gone {
                    // what is left is written by whoever let the store go ([`Store::drop`])
                    state.running = false;
                    return;
                }
                state.wanted = false;
            }
            Store::keep_chat(&saved, &chat, host.as_ref(), on);
            // not again before a moment has passed, unless the store goes meanwhile
            let state = later.state.lock().unwrap_or_else(|e| e.into_inner());
            drop(later.wake.wait_timeout_while(state, CHAT_APART, |s| !s.gone).unwrap_or_else(|e| e.into_inner()));
        };
        if std::thread::Builder::new().name("airband chat kept".into()).spawn(write).is_err() {
            // no thread to be had: written here, as before
            (state.wanted, state.running) = (false, false);
            drop(state);
            Store::keep_chat(&self.saved, &self.chat, self.host.as_ref(), self.on);
        }
    }

    /// Write the chat as it is now, and tell him the first time in a row it could not be kept.
    fn keep_chat(saved: &Mutex<Saved>, chat: &crate::kept::File<Chat>, host: Option<&Arc<dyn RadioHost>>, on: DeviceKind) {
        let save = chat.save_as(Chat::of(&saved.lock().unwrap_or_else(|e| e.into_inner())));
        if let (Some(why), Some(host)) = (save.saved().news(), host) {
            host.told(format!("{} {}", crate::kept::not_kept(why, on), lost(false, true)));
        }
    }

    /// The chat as it is now is on the disk when this returns: for a radio that is stopped.
    pub(crate) fn settle(&self) {
        self.later.state.lock().unwrap_or_else(|e| e.into_inner()).wanted = false;
        Store::keep_chat(&self.saved, &self.chat, self.host.as_ref(), self.on);
    }
}

impl Drop for Store {
    /// The store goes: its writer ends, and what of the chat it had yet to write is written here.
    fn drop(&mut self) {
        let wanted = {
            let mut state = self.later.state.lock().unwrap_or_else(|e| e.into_inner());
            state.gone = true;
            std::mem::take(&mut state.wanted)
        };
        self.later.wake.notify_all();
        if wanted {
            Store::keep_chat(&self.saved, &self.chat, self.host.as_ref(), self.on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::Rejoin;

    #[test]
    fn a_quiet_agents_last_lines_stay_on_the_phone_when_others_fill_the_chat() {
        let line = |seq: u64, agent: Option<&str>, to: &[&str]| -> airband_core::radio::Message {
            serde_json::from_value(serde_json::json!({ "seq": seq, "id": format!("m{seq}"), "at": seq, "from": "a", "group": "g", "text": "t", "agent": agent, "to_agents": to })).unwrap()
        };
        // a quiet agent said two things and he answered it; then a busy one said more than the phone keeps in all
        let mut history = vec![line(1, Some("quiet"), &[]), line(2, Some("quiet"), &[]), line(3, None, &["quiet"])];
        history.extend((4..=(HISTORY_KEEP as u64 + 100)).map(|seq| line(seq, Some("busy"), &[])));
        trim(&mut history, &Default::default());
        let kept: Vec<u64> = history.iter().map(|m| m.seq).collect();
        assert_eq!(&kept[..4], [1, 2, 3, 101], "the quiet agent's lines, then the newest of everyone");
        assert_eq!(kept.len(), 3 + HISTORY_KEEP);

        let mut queued = line(0, None, &["busy"]);
        queued.his = true;
        queued.delivery = airband_core::radio::Delivery::Queued;
        history.insert(0, queued);
        trim(&mut history, &Default::default());
        assert_eq!(history[0].seq, 0);
        history[0].delivery = airband_core::radio::Delivery::Cancelled;
        trim(&mut history, &Default::default());
        assert_eq!(history[0].seq, 1);
    }

    #[test]
    fn what_he_said_while_the_file_could_not_be_read_still_goes_once_it_reads() {
        let said = |id: &str| Outgoing::new(id.into(), id.into(), None, None, None, Vec::new(), Vec::new());
        let line = |id: &str, seq: u64, text: &str| -> airband_core::radio::Message { serde_json::from_value(serde_json::json!({ "seq": seq, "id": id, "at": seq, "from": "a", "group": "g", "text": text })).unwrap() };
        let mut found = Saved { outbox: vec![said("before")], history: vec![line("m1", 1, "old"), line("m2", 2, "kept")], after: 2, rev: 4, radio: "radio-kept".into(), computer: "studio".into(), model: String::new(), relay_knew: false, direct: Vec::new(), log: String::new() };
        let since = Saved { outbox: vec![said("meanwhile"), said("before")], history: vec![line("m1", 1, "new"), line("m3", 3, "since")], after: 3, rev: 6, radio: "radio-new".into(), computer: String::new(), model: String::new(), relay_knew: true, direct: vec!["http://192.168.1.20:7777".into()], log: String::new() };
        found.rejoin(since);
        assert_eq!(found.outbox.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["before", "meanwhile"]);
        assert_eq!(found.history.iter().map(|m| (m.id.as_str(), m.text.as_str())).collect::<Vec<_>>(), [("m1", "new"), ("m2", "kept"), ("m3", "since")]);
        assert_eq!((found.after, found.rev, found.radio.as_str(), found.computer.as_str(), found.relay_knew), (3, 6, "radio-kept", "studio", true));
        assert_eq!(found.direct, ["http://192.168.1.20:7777"]);
        // with no feed had since, the place the file kept stands
        let mut found = Saved { after: 9, rev: 9, ..Saved::default() };
        found.rejoin(Saved::default());
        assert_eq!((found.after, found.rev), (9, 9));
    }

    /// A host that keeps what it is told.
    #[derive(Default)]
    struct Told(Mutex<Vec<String>>);
    impl crate::Microphone for Told {}
    impl crate::Speaker for Told {}
    impl crate::Screen for Told {
        fn told(&self, text: String) {
            self.0.lock().unwrap().push(text);
        }
        fn outbox(&self, _: Vec<Outgoing>, _: Option<crate::Note>) {}
        fn unplaced(&self, _: Outgoing, _: Option<String>, _: Vec<String>) {}
        fn status(&self, _: RadioStatus) {}
        fn hearing(&self, _: String) {}
    }
    impl crate::Engine for Told {}
    impl crate::Typed for Told {}

    fn folder() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("airband-store-{}", airband_core::encode::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    /// A line of chat as a newer computer says it, with a kind this build does not know.
    const UNREADABLE_LINE: &str = r#"{"seq":2,"id":"m2","at":2,"from":"a","group":"g","text":"new","kind":"something-new"}"#;
    const READABLE_LINE: &str = r#"{"seq":1,"id":"m1","at":1,"from":"a","group":"g","text":"old"}"#;
    fn waiting(store: &Store) -> Vec<(String, String)> {
        store.saved.lock().unwrap().outbox.iter().map(|o| (o.id.clone(), o.text.clone())).collect()
    }
    fn names(dir: &std::path::Path) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        all.sort();
        all
    }

    #[test]
    fn finishing_the_older_send_last_keeps_both_messages_across_restart() {
        let dir = folder();
        let path = dir.to_str().unwrap();
        let store = Store::open(path, None);
        let first = crate::outbox::stage(&store, Outgoing::of("first".into()));
        let second = crate::outbox::stage(&store, Outgoing::of("second".into()));
        store.finish(second);
        store.finish(first);
        let kept = waiting(&Store::open(path, None));
        assert_eq!(kept.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>(), ["first", "second"]);
        // the chat's writer may still be writing there: what is left is the system's to clear
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn his_unsent_words_survive_a_line_of_chat_this_build_cannot_read() {
        // as a build from before versions kept them: in radio.json, beside the chat
        let dir = folder();
        let said = serde_json::to_string(&Outgoing::of("pick up milk".into())).unwrap();
        std::fs::write(dir.join("radio.json"), format!(r#"{{"outbox":[{said}],"history":[{READABLE_LINE},{UNREADABLE_LINE}],"after":2,"radio":"r1"}}"#)).unwrap();
        let store = Store::open(dir.to_str().unwrap(), None);
        assert_eq!(waiting(&store).iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>(), ["pick up milk"]);
        // the chat went aside alone; his words are in their own file
        let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("outbox.json")).unwrap()).unwrap();
        assert_eq!((kept["schema"].as_str(), kept["outbox"][0]["text"].as_str()), (Some("airband.kept.outbox/1"), Some("pick up milk")));
        // and so in the files this build keeps: the chat in radio.json, his words in outbox.json
        store.change(|s| s.history.clear());
        std::fs::write(dir.join("radio.json"), format!(r#"{{"schema":"airband.kept.radio/1","history":[{UNREADABLE_LINE}],"after":2}}"#)).unwrap();
        let again = Store::open(dir.to_str().unwrap(), None);
        assert_eq!(waiting(&again).iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>(), ["pick up milk"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn words_of_his_in_a_copy_of_the_chat_set_aside_before_are_taken_back_and_the_copy_let_go() {
        let dir = folder();
        let said = serde_json::to_string(&Outgoing::of("call the plumber".into())).unwrap();
        std::fs::write(dir.join("radio.json.unreadable-0a1b"), format!(r#"{{"outbox":[{said}],"history":[{UNREADABLE_LINE}],"after":2}}"#)).unwrap();
        // one with nothing of his that reads is left as it was
        std::fs::write(dir.join("radio.json.unreadable-2c3d"), b"{ half").unwrap();
        let store = Store::open(dir.to_str().unwrap(), None);
        assert_eq!(waiting(&store).iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>(), ["call the plumber"]);
        let left = names(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(left, ["outbox.json", "radio.json.unreadable-2c3d"]);
    }

    #[test]
    fn words_a_build_before_kept_as_handed_over_long_ago_are_settled_as_it_opens() {
        // as 0.9.30 left them on his phone: handed over hours ago, asked after every minute since, and shown as
        // on their way all that time
        let dir = folder();
        let store = Store::open(dir.to_str().unwrap(), None);
        let hours_ago = now_ms() - 6 * 3600 * 1000;
        store.change(|s| {
            s.outbox.push(Outgoing { stage: Stage::Handed, at: hours_ago, ..Outgoing::new("stuck".into(), "Yes".into(), None, None, None, Vec::new(), Vec::new()) });
            s.outbox.push(Outgoing { stage: Stage::Handed, ..Outgoing::of("handed just now".into()) });
            s.outbox.push(Outgoing { stage: Stage::Trying, at: hours_ago, ..Outgoing::of("still to go".into()) });
        });
        drop(store);
        let again = Store::open(dir.to_str().unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
        // the one handed long ago is gone; one just handed is still asked after, and one still to go is kept
        assert_eq!(waiting(&again).iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>(), ["handed just now", "still to go"]);
    }

    #[test]
    fn an_outbox_a_newer_build_kept_is_left_exactly_as_it_is() {
        let dir = folder();
        let newer = br#"{"schema":"airband.kept.outbox/2","outbox":{"a":"new shape"}}"#;
        std::fs::write(dir.join("outbox.json"), newer).unwrap();
        let host = Arc::new(Told::default());
        let store = Store::open(dir.to_str().unwrap(), Some(host.clone()));
        store.change(|s| s.outbox.push(Outgoing::of("new words".into())));
        let left = std::fs::read(dir.join("outbox.json")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(left, newer);
        let told = host.0.lock().unwrap().clone();
        assert!(told.iter().any(|t| t.contains("newer airband")), "{told:?}");
    }

    #[test]
    fn the_outbox_is_kept_in_the_shape_outgoing_has_always_had() {
        use airband_core::radio::{Act, Launch, Missed, NotReachable, Other, Undelivered};
        let mut o = Outgoing::new("id1".into(), "words".into(), Some("re".into()), Some("team".into()), Some("label".into()), vec!["file".into()], vec![Other { id: "a".into(), callsign: "Ace".into(), group: "g".into(), team: airband_core::ids::TeamId::new("t"), badge: "AC".into(), said: "hi".into(), ago: 3 }]);
        o.act = Some(Act::Launch(Launch { team: airband_core::ids::TeamId::new("t"), tool: Some("tool".into()), model: None, effort: Some("high".into()), task: "do it".into(), settings: Default::default(), account: None }));
        o.undelivered = Some(NotDelivered::Agents { why: Undelivered::Missed { missed: vec![Missed { agent: "a".into(), why: NotReachable::TurnedAway }] } });
        o.to = vec!["a".into()];
        o.taken_at = Some(9);
        o.picks = vec![0, 2];
        o.began_after = Some(crate::LastToHim { message: "m1".into(), agent: "a".into() });
        o.recent = vec![airband_core::radio::RecentLine { agent: Some("a".into()), his: false, to: Vec::new(), said: "142 is up".into(), ago: 30 }, airband_core::radio::RecentLine { agent: None, his: true, to: vec!["a".into()], said: "ok".into(), ago: 5 }];
        let kept = Outbox::of(std::slice::from_ref(&o));
        assert_eq!(serde_json::to_value(&kept.outbox[0]).unwrap(), serde_json::to_value(&o).unwrap());
        let back = kept.into_outgoing().remove(0);
        assert_eq!(serde_json::to_value(&back).unwrap(), serde_json::to_value(&o).unwrap());
        for act in [Act::Verdict { allow: true, always: false }, Act::Control { control: airband_core::routing::Control::Poke }, Act::Option { index: 2 }, Act::YourCall] {
            o.act = Some(act);
            assert_eq!(serde_json::to_value(&Outbox::of(std::slice::from_ref(&o)).outbox[0]).unwrap(), serde_json::to_value(&o).unwrap());
        }
    }
}
