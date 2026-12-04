//! Files he adds to what he says: sent to a computer ahead of his words, and shown in the tray meanwhile.
use super::*;

pub(super) struct Upload {
    pub(super) shown: DeskUpload,
    /// Which computer it is going to, by its id: what he sends next goes there too.
    pub(super) station: StationId,
    /// He took it off, or it is being sent somewhere else instead: stop sending.
    pub(super) dropped: Arc<AtomicBool>,
    /// The file on the device and what to call it, kept so it can be sent to another computer if his words turn
    /// out to be for an agent there.
    pub(super) file_path: String,
    pub(super) name: String,
    /// How it looks, as the phone made it ready: shown in his line from the moment he sends it.
    pub(super) look: Option<DeskLook>,
}
/// Send one attached file to a computer, keeping the tray's picture of it up to date. When it is there it is
/// armed on that computer's radio: the next thing he sends there takes it along.
pub(super) fn send_file(shared: Arc<Shared>, radio: Arc<Radio>, id: String, file_path: String, name: String, dropped: Arc<AtomicBool>) {
    thread::spawn(move || {
        let last_told = Mutex::new(std::time::Instant::now());
        let step = |sent: u64, _total: u64| {
            if dropped.load(Ordering::SeqCst) {
                return false;
            }
            if let Some(u) = shared.state.lock().unwrap().uploads_mut().iter_mut().find(|u| u.shown.id == id && Arc::ptr_eq(&u.dropped, &dropped)) {
                u.shown.sent = sent;
            }
            // the screen is told a few times a second at most, however fast the parts land
            let mut told = last_told.lock().unwrap();
            if told.elapsed() > Duration::from_millis(250) {
                *told = std::time::Instant::now();
                drop(told);
                shared.host.changed();
            }
            true
        };
        let outcome = radio.upload(&id, &file_path, &name, step);
        let after = {
            let mut state = shared.state.lock().unwrap();
            // only if this is still the sending that counts: it may have been taken off, or started again elsewhere
            if let Some(u) = state.uploads_mut().iter_mut().find(|u| u.shown.id == id && Arc::ptr_eq(&u.dropped, &dropped)) {
                let arrived = matches!(outcome, Ok(crate::radio::UploadEnd::Arrived));
                u.shown.state = if arrived { UploadState::Ready } else { UploadState::Failed };
                // why it did not get there stays with it, for him to see
                u.shown.why = outcome.as_ref().err().map(RadioError::said);
                if arrived {
                    radio.arm(id.clone());
                }
            }
            settled(&mut state)
        };
        shared.host.changed();
        if let Some(after) = after {
            after.go(&shared);
        }
    });
}
/// Words of his that wait for his files to reach the computer they are going to.
pub(super) struct AfterFiles {
    /// The id they go under, given as he sent them: his line in the chat has it from then on.
    pub(super) id: String,
    /// When he sent them, in milliseconds since 1970.
    pub(super) at: u64,
    pub(super) text: String,
    pub(super) label: Option<String>,
    pub(super) re: Option<String>,
    pub(super) room: Option<String>,
    pub(super) agent: Option<String>,
    /// Words he said aloud: the take they were heard from.
    pub(super) said: Option<String>,
}
impl AfterFiles {
    pub(super) fn go(self, shared: &Arc<Shared>) {
        // they had a computer to go to when he sent them, which is where the files went: it is still there
        let _back = deliver(shared, self.text, self.label, self.re, self.room, self.agent, self.said, Some(self.id));
    }
}
/// The words waiting for his files, taken, once none of the files is still on its way: each has got there,
/// failed (the tray says which), or been taken off.
pub(super) fn settled(state: &mut State) -> Option<AfterFiles> {
    if state.uploads.iter().any(|u| u.shown.state == UploadState::Sending) { None } else { state.after_files.take() }
}
/// His words are for a computer other than the one his files went to: each file is sent there afresh (the tray
/// shows how each one does), and the words go when the last has got there or failed.
pub(super) fn move_files(shared: &Arc<Shared>, state: &mut State, from: &StationId, to: &StationId, words: AfterFiles) -> bool {
    let (Some(to_radio), Some(from_radio)) = (state.computer(to).map(|s| s.radio.clone()), state.computer(from).map(|s| s.radio.clone())) else { return false };
    let mut moved = Vec::new();
    for u in state.uploads_mut().iter_mut() {
        u.dropped.store(true, Ordering::SeqCst);
        u.dropped = Arc::new(AtomicBool::new(false));
        moved.push((u.shown.id.clone(), u.file_path.clone(), u.name.clone(), u.dropped.clone()));
        u.station = to.clone();
        u.shown.sent = 0;
        u.shown.state = UploadState::Sending;
    }
    // words that were waiting already wait no more: said aloud, they wait in the chat to be sent again
    if let Some(take) = state.after_files.replace(words).and_then(|was| was.said) {
        shared.senses.takes.unsent(&take);
    }
    for (id, file_path, name, dropped) in moved {
        from_radio.disarm(id.clone());
        send_file(shared.clone(), to_radio.clone(), id, file_path, name, dropped);
    }
    true
}
/// A file of his going with a message: its id as it was sent, and how his line shows it.
#[derive(Clone)]
pub(super) struct Going {
    upload: String,
    shown: Shown,
}
/// How his line shows a file of his: by how it looks on the phone, with for a video the video kept on this phone
/// to play; or, when the phone has no picture of it (a PDF, a spreadsheet), by its name and size.
#[derive(Clone)]
enum Shown {
    Look { look: DeskLook, video: Option<ChatVideo> },
    File { name: String, bytes: u64 },
}
/// The files of his going with the message `id` now, kept by it: his line shows them as they look on the phone
/// ([`DeskLook`]), from the moment he sends it and after his computer has it. What is kept of lines the chat has
/// let go is let go.
pub(super) fn keep_looks(state: &mut State, id: &str, going: Vec<Going>) {
    let held: HashSet<String> = state.computers.iter().flat_map(|s| s.messages.iter().map(|m| m.id.clone()).chain(s.radio.unsent().into_iter().map(|o| o.id))).chain(state.after_files.iter().map(|w| w.id.clone())).collect();
    state.looks_mut().retain(|id, _| held.contains(id));
    if !going.is_empty() {
        state.looks_mut().insert(id.to_string(), going);
    }
}
/// How each of these files shows, by its id: as it looks, for those the phone gave a look; by name and size, for
/// the rest. A video is kept on this phone, by the computer it goes to, under the id it goes there by.
pub(super) fn looks<'a>(state: &State, going: impl Iterator<Item = &'a Upload>) -> Vec<Going> {
    going
        .map(|u| {
            let shown = match u.look.clone() {
                Some(look) => {
                    let video = look.video.then(|| ChatVideo { id: u.shown.id.clone(), bytes: u.shown.total, on_phone: state.computer(&u.station).and_then(|s| s.radio.keep_video(&u.shown.id, &u.file_path)) });
                    Shown::Look { look, video }
                }
                None => Shown::File { name: u.name.clone(), bytes: u.shown.total },
            };
            Going { upload: u.shown.id.clone(), shown }
        })
        .collect()
}
/// How far one of his files going with a message has got, from 0 to 1, while it is still on its way.
fn sent_of(state: &State, upload: &str) -> Option<f64> {
    state.uploads.iter().find(|u| u.shown.id == upload && u.shown.state == UploadState::Sending).map(|u| if u.shown.total == 0 { 0.0 } else { u.shown.sent as f64 / u.shown.total as f64 })
}

/// His files with message `id`, as the chat shows them: each as it looks on the phone, with how far it has got
/// while it is on its way. `given` are the pictures his computer's chat has for it, whose ids are used in turn
/// when there are as many.
pub(super) fn looks_of(state: &State, id: &str, given: &[ChatPicture]) -> Option<Vec<ChatPicture>> {
    let looks: Vec<(&String, &DeskLook, &Option<ChatVideo>)> = state
        .looks
        .get(id)?
        .iter()
        .filter_map(|g| match &g.shown {
            Shown::Look { look, video } => Some((&g.upload, look, video)),
            Shown::File { .. } => None,
        })
        .collect();
    // none of his files had a picture: the pictures are his computer's
    if looks.is_empty() {
        return None;
    }
    let same = given.len() == looks.len();
    Some(
        looks
            .iter()
            .enumerate()
            .map(|(i, (upload, look, video))| {
                let sent = sent_of(state, upload);
                // a video kept here and since let go is fetched from his computer, by what its chat says of it
                let video = Option::clone(video).map(|v| ChatVideo { on_phone: v.on_phone.filter(|f| std::path::Path::new(f).is_file()), ..v });
                ChatPicture { id: if same { given[i].id.clone() } else { (*upload).clone() }, width: look.width, height: look.height, on_phone: Some(look.still.clone()), seconds: look.seconds, sent, video }
            })
            .collect(),
    )
}

/// His files with no picture going with message `id`, as the chat shows them: by the name he picked them under
/// and their size, with how far each has got while it is on its way. Nothing when the phone keeps no such file for
/// it: then they are as his computer's chat has them.
pub(super) fn files_of(state: &State, id: &str) -> Option<Vec<ChatFile>> {
    let files: Vec<ChatFile> = state
        .looks
        .get(id)?
        .iter()
        .filter_map(|g| match &g.shown {
            Shown::File { name, bytes } => Some(ChatFile { name: name.clone(), bytes: *bytes, sent: sent_of(state, &g.upload), id: None }),
            Shown::Look { .. } => None,
        })
        .collect();
    (!files.is_empty()).then_some(files)
}

/// A computer's pictures as the chat shows them: a video kept on this phone (sent from here, or fetched
/// before) plays from here.
pub(super) fn videos_on_phone(radio: &Radio, given: &[ChatPicture]) -> Vec<ChatPicture> {
    given
        .iter()
        .map(|p| match &p.video {
            Some(v) => {
                let kept = radio.store.video(&v.id);
                ChatPicture { video: Some(ChatVideo { on_phone: kept.is_file().then(|| kept.display().to_string()), ..v.clone() }), ..p.clone() }
            }
            None => p.clone(),
        })
        .collect()
}

/// Where the files he attached are, among his computers now: everything attached to one message goes to one
/// computer, the first file's.
pub(super) fn files_at(state: &State) -> Option<StationId> {
    state.uploads.first().filter(|u| state.computer(&u.station).is_some()).map(|u| u.station.clone())
}
#[uniffi::export]
impl Desk {
    /// Attach a file from the device (a photo, a video, any other file): it starts on its way to the computer at once, and goes
    /// to whoever his next words go to. `name` is what to call it there; its extension says what it is. Returns
    /// its id straight away; [`DeskView::uploads`] shows how far it has got. Err when there is no computer for
    /// it to go to: none is paired, or several are and none is chosen as the main one.
    /// `look` is how it looks, as the phone made it ready: his line shows it from the moment he sends it.
    #[allow(clippy::too_many_arguments)]
    pub fn attach(&self, file_path: String, name: String, look: Option<DeskLook>, re: Option<String>, room: Option<String>, agent: Option<String>) -> Result<String, RadioError> {
        let id = random_hex(12);
        let dropped = Arc::new(AtomicBool::new(false));
        let total = airband_io::files::metadata(std::path::Path::new(&file_path)).map(|m| m.len()).unwrap_or(0);
        // larger than his computer takes: refused before any of it goes
        if let Some(why) = crate::attach_refusal(total) {
            return Err(crate::choices::told(why));
        }
        let radio = {
            let mut state = self.shared.state.lock().unwrap();
            // everything attached to one message goes to one computer: the first file's, else where his next
            // words go, which the message he picked says
            let re = re.or_else(|| state.picked.clone());
            let station = files_at(&state).or_else(|| pick_station(&state, "", re.as_deref(), room.as_deref(), agent.as_deref())).ok_or_else(RadioError::no_computer)?;
            let radio = state.computer(&station).map(|s| s.radio.clone()).ok_or_else(RadioError::no_computer)?;
            state.uploads_mut().push(Upload { shown: DeskUpload { id: id.clone(), name: name.clone(), sent: 0, total, state: UploadState::Sending, why: None, part: None }, station, dropped: dropped.clone(), file_path: file_path.clone(), name: name.clone(), look });
            radio
        };
        self.shared.host.changed();
        send_file(self.shared.clone(), radio, id.clone(), file_path, name, dropped);
        Ok(id)
    }
    /// Take an attached file off again before it is sent.
    pub fn detach(&self, id: String) {
        let radio = {
            let mut state = self.shared.state.lock().unwrap();
            let Some(i) = state.uploads.iter().position(|u| u.shown.id == id) else { return };
            let gone = state.uploads_mut().remove(i);
            gone.dropped.store(true, Ordering::SeqCst);
            (state.computer(&gone.station).map(|s| s.radio.clone()), settled(&mut state))
        };
        if let (Some(radio), _) = &radio {
            radio.disarm(id);
        }
        self.shared.host.changed();
        if let (_, Some(after)) = radio {
            after.go(&self.shared);
        }
    }
}
