//! Files he adds to what he says: sent to a computer ahead of his words, and shown in the tray meanwhile. When he
//! sends, everything in the tray becomes that message's, and the tray is empty.
use super::*;

pub(super) struct Upload {
    pub(super) shown: DeskUpload,
    /// Which computer it is going to, by its id: what he sends next goes there too.
    pub(super) station: StationId,
    /// The message he sent it with, by that message's id, from the moment he sent it; nothing while it is in
    /// the tray. From then on it is that message's alone: the tray no longer has it, taking things off the tray
    /// never touches it, and nothing he sends later takes it. Being made ready, getting there, failing and
    /// trying again all change that message.
    pub(super) message: Option<String>,
    /// He took it off, or it is being sent somewhere else instead: stop sending.
    pub(super) dropped: Arc<AtomicBool>,
    /// The file on the device and what to call it, kept so it can be sent to another computer if his words turn
    /// out to be for an agent there, or sent again after it failed. No file yet while the phone makes it ready.
    pub(super) file_path: String,
    pub(super) name: String,
    /// How it looks, as the phone made it ready: shown in his line from the moment he sends it.
    pub(super) look: Option<DeskLook>,
}
impl Upload {
    /// Whether it went with message `id`.
    pub(super) fn with(&self, id: &str) -> bool {
        self.message.as_deref() == Some(id)
    }
}
/// Send one attached file to a computer, keeping the tray's picture of it, or the line of the message it went
/// with, up to date. One still in the tray is armed on that computer's radio when it is there: the next thing he
/// says there takes it along. One that went with a message waits for that message alone.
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
        let leaving = {
            let mut state = shared.state.lock().unwrap();
            // only if this is still the sending that counts: it may have been taken off, or started again elsewhere
            if let Some(u) = state.uploads_mut().iter_mut().find(|u| u.shown.id == id && Arc::ptr_eq(&u.dropped, &dropped)) {
                let arrived = matches!(outcome, Ok(crate::radio::UploadEnd::Arrived));
                u.shown.state = if arrived { UploadState::Ready } else { UploadState::Failed };
                // why it did not get there stays with it, for him to see
                u.shown.why = outcome.as_ref().err().map(RadioError::said);
                if arrived && u.message.is_none() {
                    radio.arm(id.clone());
                }
            }
            settled(&mut state)
        };
        shared.host.changed();
        go(&shared, leaving);
    });
}
/// Words of his waiting for the files he sent with them: made ready on the phone, then on their way to the
/// computer the words go to. Shown as his line meanwhile; sent, with every one of the files, once each has got
/// there. One that failed holds them, shown as not delivered, to try again or delete: nothing of his is let go.
/// Words with no files of their own wait as well while words he sent before them to the same computer wait, so
/// they reach it in the order he said them.
pub(super) struct AfterFiles {
    /// The id they go under, given as he sent them: his line in the chat has it from then on.
    pub(super) id: String,
    /// The computer they go to, which is where their files go.
    pub(super) station: StationId,
    /// What goes, as it will go, but for the files.
    pub(super) out: Outgoing,
    /// Words he said aloud: the take they were heard from.
    pub(super) said: Option<String>,
}
/// The outbox already owns the message. Disk writes and callbacks run outside the desk lock.
#[must_use]
pub(super) struct Leaving {
    said: Option<String>,
    queued: Result<(Arc<Radio>, crate::store::PendingSave), String>,
}

pub(super) fn go(shared: &Arc<Shared>, leaving: Vec<Leaving>) {
    for Leaving { said, queued } in leaving {
        match queued {
            Ok((radio, save)) => {
                if let Some(take) = said {
                    shared.senses.takes.sent(&take);
                }
                radio.finish_send(save);
            }
            Err(text) => match said {
                Some(take) => shared.senses.takes.unsent(&take),
                None => shared.host.note(format!("Not sent: that computer is no longer paired. \u{201c}{text}\u{201d}"), NoteLevel::Error),
            },
        }
    }
}
/// The words that wait for nothing any more, taken, oldest first: each of their files has got there, and no
/// words he sent before them to the same computer still wait. Their files leave the phone's list with them.
pub(super) fn settled(state: &mut State) -> Vec<Leaving> {
    let mut held: Vec<StationId> = Vec::new();
    let mut going = Vec::new();
    for w in std::mem::take(&mut state.after_files) {
        let waits = held.contains(&w.station) || state.uploads.iter().any(|u| u.with(&w.id) && u.shown.state != UploadState::Ready);
        if waits {
            held.push(w.station.clone());
            state.after_files.push(w);
        } else {
            going.push(w);
        }
    }
    going
        .into_iter()
        .map(|words| {
            let files: Vec<String> = state.uploads.iter().filter(|u| u.with(&words.id)).map(|u| u.shown.id.clone()).collect();
            if !files.is_empty() {
                state.uploads_mut().retain(|u| !u.with(&words.id));
            }
            // the message he answers stops waiting on him only now that his answer goes
            if let Some(re) = &words.out.re {
                state.answered.insert(re.clone());
            }
            // Move straight from the upload queue into the radio's outbox while the desk
            // is locked. A refresh or another send can only see one side of the handoff.
            let AfterFiles { station, out, said, .. } = words;
            let queued = if let Some(computer) = state.computer(&station) {
                let radio = computer.radio.clone();
                let tray: Vec<_> = state.uploads.iter().map(|u| u.shown.id.clone()).collect();
                for file in &files {
                    radio.disarm(file.clone());
                }
                let save = radio.stage_his(Outgoing { attachments: files, ..out }, &tray);
                Ok((radio, save))
            } else {
                Err(out.label.unwrap_or(out.text))
            };
            Leaving { said, queued }
        })
        .collect()
}
/// Everything in the tray is message `id`'s from now on, to go with it to computer `to`: out of the tray, and
/// never taken by anything he sends later. One on another computer is sent to `to` afresh; one that failed is
/// tried again, now that he has sent it; one still being made ready goes to `to` once it is.
pub(super) fn bind(shared: &Arc<Shared>, state: &mut State, id: &str, to: &StationId) {
    if state.uploads.iter().all(|u| u.message.is_some()) {
        return;
    }
    let radio = |state: &State, at: &StationId| state.computer(at).map(|s| s.radio.clone());
    let to_radio = radio(state, to);
    let mut armed = Vec::new();
    let mut again = Vec::new();
    for u in state.uploads_mut().iter_mut().filter(|u| u.message.is_none()) {
        u.message = Some(id.to_string());
        armed.push((u.station.clone(), u.shown.id.clone()));
        let moved = u.station != *to;
        u.station = to.clone();
        if moved || u.shown.state == UploadState::Failed {
            if !u.file_path.is_empty() && std::path::Path::new(&u.file_path).is_file() {
                u.dropped.store(true, Ordering::SeqCst);
                u.dropped = Arc::new(AtomicBool::new(false));
                u.shown.sent = 0;
                u.shown.state = UploadState::Sending;
                u.shown.why = None;
                again.push((u.shown.id.clone(), u.file_path.clone(), u.name.clone(), u.dropped.clone()));
            } else if moved {
                // Restored from a taken-back message on another computer and no local copy remains to re-upload.
                u.shown.state = UploadState::Failed;
                u.shown.why = Some("Attach this file again to send it to another computer.".into());
            }
        }
    }
    // armed on a radio, a file would go with whatever is said there next: it goes with this message by its id
    for (at, file) in armed {
        if let Some(r) = radio(state, &at) {
            r.disarm(file);
        }
    }
    if let Some(to_radio) = to_radio {
        for (file, path, name, dropped) in again {
            send_file(shared.clone(), to_radio.clone(), file, path, name, dropped);
        }
    }
}
/// Why words waiting for their files are held, as the line that says they are not delivered: a file of theirs
/// did not get there. Nothing while none failed.
pub(super) fn why_held(state: &State, id: &str) -> Option<String> {
    let failed = state.uploads.iter().find(|u| u.with(id) && u.shown.state == UploadState::Failed)?;
    let what = match &failed.look {
        Some(look) if look.video => "The video".to_string(),
        Some(_) => "The photo".to_string(),
        None => failed.name.clone(),
    };
    Some(match (&failed.shown.why, failed.file_path.is_empty()) {
        // never made ready on the phone: why, as the phone said it
        (Some(why), true) => format!("Not delivered. {why}"),
        (Some(why), false) => format!("Not delivered. {what} did not reach your computer. {why}"),
        (None, _) => format!("Not delivered. {what} did not reach your computer."),
    })
}
/// A file of his going with a message: its id as it was sent, where it was uploaded, and how his line shows it.
#[derive(Clone)]
pub(super) struct Going {
    upload: String,
    station: StationId,
    name: String,
    total: u64,
    file_path: String,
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
/// One the phone is still making ready has no look yet: it shows once it is made ([`Desk::attach_made`]).
pub(super) fn looks<'a>(state: &State, going: impl Iterator<Item = &'a Upload>) -> Vec<Going> {
    going
        .filter(|u| u.shown.state != UploadState::Preparing)
        .map(|u| {
            let shown = match u.look.clone() {
                Some(look) => {
                    let video = look.video.then(|| ChatVideo { id: u.shown.id.clone(), bytes: u.shown.total, on_phone: state.computer(&u.station).and_then(|s| s.radio.keep_video(&u.shown.id, &u.file_path)) });
                    Shown::Look { look, video }
                }
                None => Shown::File { name: u.name.clone(), bytes: u.shown.total },
            };
            Going { upload: u.shown.id.clone(), station: u.station.clone(), name: u.name.clone(), total: u.shown.total, file_path: u.file_path.clone(), shown }
        })
        .collect()
}
/// How far one of his files going with a message has got, from 0 to 1, while it is still on its way: none of it
/// while the phone still makes it ready.
fn sent_of(state: &State, upload: &str) -> Option<f64> {
    state.uploads.iter().find(|u| u.shown.id == upload).and_then(|u| match u.shown.state {
        UploadState::Preparing => Some(0.0),
        UploadState::Sending => Some(if u.shown.total == 0 { 0.0 } else { u.shown.sent as f64 / u.shown.total as f64 }),
        UploadState::Ready | UploadState::Failed => None,
    })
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

/// Put the attachments of a taken-back message back into the tray as already uploaded on its computer, so he
/// can edit and resend without uploading them again. Falls back to server-provided video/file ids when the
/// local send record is no longer in memory (for example after an app restart).
pub(super) fn restore_from_unsend(state: &mut State, message_id: &str) {
    let mut restored: Vec<(StationId, Upload)> = Vec::new();
    if let Some(going) = state.looks.get(message_id).cloned() {
        for g in going {
            let look = match &g.shown {
                Shown::Look { look, .. } => Some(look.clone()),
                Shown::File { .. } => None,
            };
            let shown = DeskUpload {
                id: g.upload.clone(),
                name: g.name.clone(),
                sent: g.total,
                total: g.total,
                state: UploadState::Ready,
                why: None,
                part: Some(1.0),
                look: look.clone(),
            };
            restored.push((g.station.clone(), Upload { shown, station: g.station, message: None, dropped: Arc::default(), file_path: g.file_path, name: g.name, look }));
        }
    } else if let Some((computer, m)) = state.message(message_id) {
        let station = computer.id();
        let store = &computer.radio.store;
        for p in &m.pictures {
            let Some(v) = &p.video else { continue };
            let still = p
                .on_phone
                .clone()
                .filter(|path| std::path::Path::new(path).is_file())
                .or_else(|| {
                    let cached = store.pictures().join(format!("{}.jpg", p.id));
                    cached.is_file().then(|| cached.display().to_string())
                });
            let look = still.map(|still| DeskLook { still, width: p.width, height: p.height, seconds: p.seconds, video: true });
            let file_path = v.on_phone.clone().filter(|path| std::path::Path::new(path).is_file()).unwrap_or_default();
            let shown = DeskUpload {
                id: v.id.clone(),
                name: String::new(),
                sent: v.bytes,
                total: v.bytes,
                state: UploadState::Ready,
                why: None,
                part: Some(1.0),
                look: look.clone(),
            };
            restored.push((station.clone(), Upload { shown, station: station.clone(), message: None, dropped: Arc::default(), file_path, name: String::new(), look }));
        }
        for f in &m.files {
            let Some(id) = &f.id else { continue };
            let shown = DeskUpload {
                id: id.clone(),
                name: f.name.clone(),
                sent: f.bytes,
                total: f.bytes,
                state: UploadState::Ready,
                why: None,
                part: Some(1.0),
                look: None,
            };
            restored.push((station.clone(), Upload { shown, station: station.clone(), message: None, dropped: Arc::default(), file_path: String::new(), name: f.name.clone(), look: None }));
        }
    }
    let mut armed = Vec::new();
    for (station, upload) in restored {
        if state.computer(&station).is_none() {
            continue;
        }
        if state.uploads.iter().any(|u| u.message.is_none() && u.shown.id == upload.shown.id) {
            continue;
        }
        armed.push((station, upload.shown.id.clone()));
        state.uploads_mut().push(upload);
    }
    for (station, id) in armed {
        if let Some(c) = state.computer(&station) {
            c.radio.arm(id);
        }
    }
}

/// Where the files in the tray are, among his computers now: everything attached to one message goes to one
/// computer, the first file's. What went with a message already is that message's, wherever it is.
pub(super) fn files_at(state: &State) -> Option<StationId> {
    state.uploads.iter().find(|u| u.message.is_none()).filter(|u| state.computer(&u.station).is_some()).map(|u| u.station.clone())
}
/// A file that went with message `id` and was never made ready on the phone is let go of from it: there is
/// nothing of it to send. His line no longer shows it.
fn let_go_unmade(state: &mut State, id: &str) {
    let unmade: Vec<String> = state.uploads.iter().filter(|u| u.with(id) && u.shown.state == UploadState::Failed && u.file_path.is_empty()).map(|u| u.shown.id.clone()).collect();
    if unmade.is_empty() {
        return;
    }
    state.uploads_mut().retain(|u| !unmade.contains(&u.shown.id));
    if let Some(going) = state.looks_mut().get_mut(id) {
        going.retain(|g| !unmade.contains(&g.upload));
    }
}
/// Words waiting for their files under `id`, let go of with those files. Nothing when none wait under it.
pub(super) fn let_go(state: &mut State, id: &str) -> Option<AfterFiles> {
    let i = state.after_files.iter().position(|w| w.id == id)?;
    let words = state.after_files.remove(i);
    let armed: Vec<(StationId, String)> = state.uploads.iter().filter(|u| u.with(id)).map(|u| (u.station.clone(), u.shown.id.clone())).collect();
    if !armed.is_empty() {
        state.uploads_mut().retain(|u| {
            let theirs = u.with(id);
            if theirs {
                u.dropped.store(true, Ordering::SeqCst);
            }
            !theirs
        });
    }
    for (at, file) in armed {
        if let Some(c) = state.computer(&at) {
            c.radio.disarm(file);
        }
    }
    Some(words)
}
impl Desk {
    /// Words waiting for their files, sent again: each file of theirs that failed is sent again; one the phone
    /// never made ready is let go of, having nothing to send. False when no words of his wait under `id`.
    pub(super) fn files_again(&self, id: &str) -> bool {
        let leaving = {
            let mut state = self.shared.state.lock().unwrap();
            let Some(words) = state.after_files.iter().find(|w| w.id == id) else { return false };
            // If preparation failed, there is no file on disk to retry. Never turn
            // a photo-only send into an empty message.
            if words.out.text.is_empty() && state.uploads.iter().filter(|u| u.with(id)).all(|u| u.shown.state == UploadState::Failed && u.file_path.is_empty()) {
                drop(state);
                self.shared.host.note("Delete this message and attach the file again.".into(), NoteLevel::Error);
                return true;
            }
            let station = words.station.clone();
            let_go_unmade(&mut state, id);
            let radio = state.computer(&station).map(|s| s.radio.clone());
            let mut again = Vec::new();
            if radio.is_some() {
                for u in state.uploads_mut().iter_mut().filter(|u| u.with(id) && u.shown.state == UploadState::Failed) {
                    u.dropped.store(true, Ordering::SeqCst);
                    u.dropped = Arc::new(AtomicBool::new(false));
                    u.shown.sent = 0;
                    u.shown.state = UploadState::Sending;
                    u.shown.why = None;
                    u.station = station.clone();
                    again.push((u.shown.id.clone(), u.file_path.clone(), u.name.clone(), u.dropped.clone()));
                }
            }
            if let Some(radio) = radio {
                for (file, path, name, dropped) in again {
                    send_file(self.shared.clone(), radio.clone(), file, path, name, dropped);
                }
            }
            settled(&mut state)
        };
        go(&self.shared, leaving);
        self.shared.host.changed();
        true
    }
    /// Words waiting for their files, let go of with their files. Their words, for putting back where he types;
    /// nothing when no words of his wait under `id`.
    pub(super) fn files_discarded(&self, id: &str) -> Option<Outgoing> {
        let (words, leaving) = {
            let mut state = self.shared.state.lock().unwrap();
            let words = let_go(&mut state, id)?;
            // words he sent after them to the same computer no longer wait for them
            (words, settled(&mut state))
        };
        go(&self.shared, leaving);
        self.shared.host.changed();
        Some(words.out)
    }
}
#[uniffi::export]
impl Desk {
    /// Attach a file from the device (a photo, a video, any other file) that the phone has made ready already:
    /// [`Desk::attach_later`] and [`Desk::attach_made`] at once. Returns its id straight away.
    #[allow(clippy::too_many_arguments)]
    pub fn attach(&self, file_path: String, name: String, look: Option<DeskLook>, re: Option<String>, room: Option<String>, agent: Option<String>) -> Result<String, RadioError> {
        let total = airband_io::files::metadata(std::path::Path::new(&file_path)).map(|m| m.len()).unwrap_or(0);
        // larger than his computer takes: refused before any of it goes, and never shown
        if let Some(why) = crate::attach_refusal(total) {
            return Err(crate::choices::told(why));
        }
        let id = self.attach_later(re, room, agent)?;
        self.attach_made(id.clone(), file_path, name, look)?;
        Ok(id)
    }
    /// Something he attached is in the tray from the moment he picks it, while the phone makes it ready to send
    /// (shrinks a photo, makes a video smaller, copies a file): its id, straight away. Sent with his next words
    /// even while it is still being made ready: it goes with them, and they wait for it. [`Desk::attach_made`]
    /// gives its file once there is one, [`Desk::attach_unmade`] says why there is none. Err when there is no
    /// computer for it to go to: none is paired, or several are and none is chosen as the main one.
    pub fn attach_later(&self, re: Option<String>, room: Option<String>, agent: Option<String>) -> Result<String, RadioError> {
        let id = random_hex(12);
        {
            let mut state = self.shared.state.lock().unwrap();
            // everything attached to one message goes to one computer: the first file's, else where his next
            // words go, which the message he picked says
            let re = re.or_else(|| state.picked.clone());
            let station = files_at(&state).or_else(|| pick_station(&state, "", re.as_deref(), room.as_deref(), agent.as_deref())).ok_or_else(RadioError::no_computer)?;
            state.computer(&station).ok_or_else(RadioError::no_computer)?;
            let shown = DeskUpload { id: id.clone(), name: String::new(), sent: 0, total: 0, state: UploadState::Preparing, why: None, part: None, look: None };
            state.uploads_mut().push(Upload { shown, station, message: None, dropped: Arc::default(), file_path: String::new(), name: String::new(), look: None });
        }
        self.shared.host.changed();
        Ok(id)
    }
    /// The phone has made ready what [`Desk::attach_later`] gave `id` for: it starts on its way to the computer at
    /// once, whether it is still in the tray or went with a message already. `name` is what to call it there;
    /// its extension says what it is. `look` is how it looks: his line shows it from the moment he sends it. Err
    /// when it is larger than his computer takes (it shows as failed, with why), or it was taken off meanwhile
    /// (nothing of it is kept: the phone lets go of its file).
    pub fn attach_made(&self, id: String, file_path: String, name: String, look: Option<DeskLook>) -> Result<(), RadioError> {
        let total = airband_io::files::metadata(std::path::Path::new(&file_path)).map(|m| m.len()).unwrap_or(0);
        let refused = crate::attach_refusal(total);
        let (radio, dropped, leaving) = {
            let mut state = self.shared.state.lock().unwrap();
            let Some(u) = state.uploads.iter().find(|u| u.shown.id == id && u.shown.state == UploadState::Preparing) else { return Err(RadioError::gone("file")) };
            let (station, message) = (u.station.clone(), u.message.clone());
            let radio = state.computer(&station).map(|s| s.radio.clone());
            let dropped = Arc::new(AtomicBool::new(false));
            let u = state.uploads_mut().iter_mut().find(|u| u.shown.id == id).expect("found above");
            u.file_path = file_path.clone();
            u.name = name.clone();
            u.look = look;
            u.dropped = dropped.clone();
            u.shown.name = name.clone();
            u.shown.total = total;
            // larger than his computer takes, or its computer let go of meanwhile: failed, with why
            match (&refused, &radio) {
                (Some(why), _) => (u.shown.state, u.shown.why) = (UploadState::Failed, Some(why.clone())),
                (None, None) => (u.shown.state, u.shown.why) = (UploadState::Failed, Some(RadioError::no_computer().said())),
                (None, Some(_)) => u.shown.state = UploadState::Sending,
            }
            // a message it went with shows it as it looks now
            if let Some(message) = &message {
                let going = looks(&state, state.uploads.iter().filter(|u| u.with(message)));
                state.looks_mut().insert(message.clone(), going);
            }
            (radio.filter(|_| refused.is_none()), dropped, settled(&mut state))
        };
        self.shared.host.changed();
        go(&self.shared, leaving);
        match (refused, radio) {
            (Some(why), _) => Err(crate::choices::told(why)),
            (None, None) => Err(RadioError::no_computer()),
            (None, Some(radio)) => {
                send_file(self.shared.clone(), radio, id, file_path, name, dropped);
                Ok(())
            }
        }
    }
    /// The phone could not make ready what [`Desk::attach_later`] gave `id` for: `why`, in words for him. In the
    /// tray it shows as failed; with a message, the message shows as not delivered, with why.
    pub fn attach_unmade(&self, id: String, why: String) {
        {
            let mut state = self.shared.state.lock().unwrap();
            if let Some(u) = state.uploads_mut().iter_mut().find(|u| u.shown.id == id && u.shown.state == UploadState::Preparing) {
                u.shown.state = UploadState::Failed;
                u.shown.why = Some(why);
            }
        }
        self.shared.host.changed();
    }
    /// Take an attached file off the tray again before it is sent. One that went with a message is that
    /// message's: taking things off the tray never touches it.
    pub fn detach(&self, id: String) {
        let radio = {
            let mut state = self.shared.state.lock().unwrap();
            let Some(i) = state.uploads.iter().position(|u| u.shown.id == id && u.message.is_none()) else { return };
            let gone = state.uploads_mut().remove(i);
            gone.dropped.store(true, Ordering::SeqCst);
            state.computer(&gone.station).map(|s| s.radio.clone())
        };
        if let Some(radio) = radio {
            radio.disarm(id);
        }
        self.shared.host.changed();
    }
}
