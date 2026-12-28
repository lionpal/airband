//! Reading aloud and looking closer: call mode, a message whole, a picture, and how each computer is reached.
use super::*;

#[uniffi::export]
impl Desk {
    /// Call mode on every computer: transmissions are spoken one at a time and the microphone opens after each.
    pub fn set_call_mode(&self, on: bool) {
        let radios: Vec<Arc<Radio>> = {
            let mut state = self.shared.state.lock().unwrap();
            state.calling = on;
            state.radios()
        };
        if !on {
            self.shared.floor.clear();
        }
        // with no voice chosen there is nothing to read aloud with: he is told now, where he turned it on
        if on && !self.shared.senses.mouth.ready() {
            self.shared.host.note(crate::voice::nothing_chosen(), NoteLevel::Warning);
        }
        radios.iter().for_each(|r| r.set_call_mode(on));
    }
    /// Speak a short warning shown by the app on a call. Wait for the current exchange to
    /// finish. A voice failure here must not make another warning about the same failure.
    /// Blocks while speaking. The caller serializes its notices.
    pub fn announce(&self, text: String) -> bool {
        let here = &self.shared;
        let stop = || !here.state.lock().unwrap().calling;
        if text.trim().is_empty() || stop() || !here.senses.mouth.ready() {
            return false;
        }
        // The empty id stands for this device. It never goes to a tower.
        let local = ComputerHost { shared: here.clone(), station: StationId::new("") };
        here.floor.take(&local.station);
        let heard = !stop() && here.senses.mouth.say(&local, &text, &stop, &|| {
            here.host.status(RadioStatus::Speaking { agent: None, callsign: None });
        }).is_ok();
        if here.floor.release(&local.station, true) {
            here.host.status(RadioStatus::Idle);
        }
        heard
    }
    /// The app was put away, its sound going out hands free (headphones, a car) or not (the phone's own
    /// speaker). A call goes on with the screen off only hands free: from the phone's speaker it ends. Whether it
    /// ended: the host then lets its audio go.
    pub fn put_away(&self, hands_free: bool) -> bool {
        let ends = self.shared.state.lock().unwrap().calling && !hands_free;
        if ends {
            self.set_call_mode(false);
        }
        ends
    }
    /// Exactly what the agent wrote. Asked of each computer that has the message until one answers. Blocks:
    /// call it off the main thread.
    pub fn full(&self, message_id: String) -> Result<String, RadioError> {
        let radios: Vec<Arc<Radio>> = self.shared.state.lock().unwrap().computers.iter().filter(|s| s.messages.iter().any(|m| m.id == message_id)).map(|s| s.radio.clone()).collect();
        let mut failed = RadioError::gone("message");
        for radio in radios {
            match radio.more(message_id.clone(), true) {
                Ok(text) => return Ok(text),
                Err(e) => failed = e,
            }
        }
        Err(failed)
    }
    /// He opened a long message to read all of it: what the agent wrote is fetched, and the view has it, or
    /// that it is on its way, or why it could not be had ([`DeskView::whole`]). Kept while the message is in
    /// the chat; asked again only after a failure. Returns at once.
    pub fn open_whole(&self, message_id: String) {
        {
            let mut state = self.shared.state.lock().unwrap();
            if matches!(state.whole.get(&message_id), Some(DeskWhole::Loading | DeskWhole::Here { .. })) {
                return;
            }
            // what was fetched of messages the chat no longer has is let go
            let held: HashSet<String> = state.computers.iter().flat_map(|s| s.messages.iter().map(|m| m.id.clone())).collect();
            state.whole.retain(|id, _| held.contains(id));
            state.whole.insert(message_id.clone(), DeskWhole::Loading);
        }
        self.shared.host.changed();
        let desk = Desk::on(self.shared.clone());
        thread::spawn(move || {
            let got = match desk.full(message_id.clone()) {
                Ok(text) => DeskWhole::Here { text },
                Err(e) => DeskWhole::Failed { why: e.said() },
            };
            desk.shared.state.lock().unwrap().whole.insert(message_id, got);
            desk.shared.host.changed();
        });
    }
    /// Read a message to him, a question before he answers it or the latest an agent said, as a call reads it:
    /// who said it, then its line in the chat's words, in the voice he chose on this device. Blocks until it has
    /// been heard or [`Desk::stop_reading`] is called. Whether it was heard to its end; Err when no computer
    /// has the message now.
    pub fn read_question(&self, message_id: String) -> Result<bool, RadioError> {
        Ok(self.owner(&message_id)?.read_question(&message_id))
    }
    /// Leave off reading aloud. The host stops what is already playing.
    pub fn stop_reading(&self) {
        let radios = self.shared.state.lock().unwrap().radios();
        radios.iter().for_each(|r| r.hush());
    }
    /// One of a message's pictures, as a file on the device. Blocks: call it off the main thread.
    pub fn picture(&self, message_id: String, picture_id: String) -> Result<String, RadioError> {
        self.owner(&message_id)?.picture(picture_id)
    }
    /// He plays a video in the chat: the view has it as a file on this phone at once when it is kept here,
    /// and otherwise it is fetched from his computer (the one `message_id` is on) and kept, with how much has
    /// come meanwhile, or why it could not be had ([`DeskView::videos`]). Asked again only after a failure.
    /// Returns at once.
    pub fn open_video(&self, message_id: String, video: ChatVideo) {
        let radio = {
            let mut state = self.shared.state.lock().unwrap();
            let radio = state.computers.iter().find(|s| s.messages.iter().any(|m| m.id == message_id)).map(|s| s.radio.clone());
            let kept = radio.as_ref().map(|r| r.store.video(&video.id));
            match video_from(&video, kept.as_deref()) {
                VideoFrom::Phone(path) => {
                    state.videos_mut().insert(video.id.clone(), DeskVideo::Here { path });
                    drop(state);
                    self.shared.host.changed();
                    return;
                }
                VideoFrom::Computer if matches!(state.videos.get(&video.id), Some(DeskVideo::Loading { .. })) => return,
                VideoFrom::Computer => {}
            }
            let Some(radio) = radio else {
                state.videos_mut().insert(video.id.clone(), DeskVideo::Failed { why: RadioError::gone("video").said() });
                drop(state);
                self.shared.host.changed();
                return;
            };
            state.videos_mut().insert(video.id.clone(), DeskVideo::Loading { got: 0.0 });
            radio
        };
        self.shared.host.changed();
        let shared = self.shared.clone();
        thread::spawn(move || {
            let last_told = Mutex::new(std::time::Instant::now());
            let step = |got: u64| {
                let part = if video.bytes == 0 { 0.0 } else { (got as f64 / video.bytes as f64).min(1.0) };
                shared.state.lock().unwrap().videos_mut().insert(video.id.clone(), DeskVideo::Loading { got: part });
                // the screen is told a few times a second at most, however fast the parts land
                let mut told = last_told.lock().unwrap();
                if told.elapsed() > Duration::from_millis(250) {
                    *told = std::time::Instant::now();
                    drop(told);
                    shared.host.changed();
                }
            };
            let got = match radio.video(&video.id, video.bytes, step) {
                Ok(path) => DeskVideo::Here { path },
                Err(e) => DeskVideo::Failed { why: e.said() },
            };
            shared.state.lock().unwrap().videos_mut().insert(video.id, got);
            shared.host.changed();
        });
    }
    /// Local path of a video if it is already on this device (either sent from here or cached from a prior play).
    /// Also records it in [`DeskView::videos`] so Save/Share sees it immediately.
    pub fn video_cached(&self, message_id: String, video: ChatVideo) -> Option<String> {
        let mut state = self.shared.state.lock().unwrap();
        let kept = state
            .computers
            .iter()
            .find(|s| s.messages.iter().any(|m| m.id == message_id))
            .map(|s| s.radio.store.video(&video.id));
        match video_from(&video, kept.as_deref()) {
            VideoFrom::Phone(path) => {
                if state.videos.get(&video.id) != Some(&DeskVideo::Here { path: path.clone() }) {
                    state.videos_mut().insert(video.id, DeskVideo::Here { path: path.clone() });
                    drop(state);
                    self.shared.host.changed();
                }
                Some(path)
            }
            VideoFrom::Computer => None,
        }
    }
    /// Read a byte range of a video for progressive streaming playback: reads directly from the local file when
    /// cached, or fetches only the needed 120 KiB chunk(s) with parallel read-ahead and promotes the stream to
    /// disk once every chunk has arrived. Blocks: call it off the main thread.
    pub fn video_slice(&self, message_id: String, video: ChatVideo, offset: u64, length: u32) -> Result<DeskVideoSlice, RadioError> {
        let (on_phone, radio) = {
            let state = self.shared.state.lock().unwrap();
            let radio = state.computers.iter().find(|s| s.messages.iter().any(|m| m.id == message_id)).map(|s| s.radio.clone());
            let on_phone = video.on_phone.as_deref().map(std::path::Path::new).filter(|f| f.is_file()).map(|f| f.to_path_buf());
            (on_phone, radio)
        };
        if let Some(path) = on_phone {
            let total = airband_io::files::metadata(&path).map_err(|_| RadioError::gone("video"))?.len();
            let cached_path = Some(path.display().to_string());
            if offset >= total || length == 0 {
                return Ok(DeskVideoSlice { data: Vec::new(), total, cached_path });
            }
            let want = u64::from(length).min(total - offset).min(4 * airband_core::radio::PICTURE_PART as u64);
            let data = airband_io::files::read_part(&path, offset, want).map_err(|_| RadioError::gone("video"))?;
            return Ok(DeskVideoSlice { data, total, cached_path });
        }
        let radio = radio.ok_or_else(|| RadioError::gone("video"))?;
        let slice = radio.video_slice(&video.id, video.bytes, offset, length)?;
        if let Some(path) = &slice.cached_path {
            let mut state = self.shared.state.lock().unwrap();
            if state.videos.get(&video.id) != Some(&DeskVideo::Here { path: path.clone() }) {
                state.videos_mut().insert(video.id, DeskVideo::Here { path: path.clone() });
                drop(state);
                self.shared.host.changed();
            }
        }
        Ok(slice)
    }
    /// Stop speculative read-ahead for a video stream when its player closes.
    pub fn cancel_video_stream(&self, video_id: String) {
        let radios: Vec<Arc<Radio>> = self.shared.state.lock().unwrap().computers.iter().map(|s| s.radio.clone()).collect();
        for radio in radios {
            radio.cancel_video_stream(&video_id);
        }
    }
    /// He opens a file an agent sent him: the view has it as a file on this phone at once when it is kept here,
    /// and otherwise it is fetched from his computer (the one `message_id` is on) and kept, with how much has
    /// come meanwhile, or why it could not be had ([`DeskView::files`]). Asked again only after a failure.
    /// Returns at once. A file with no id (one he attached) is his phone's own, and nothing is done.
    pub fn open_file(&self, message_id: String, file: ChatFile) {
        let Some(id) = file.id.clone() else { return };
        let radio = {
            let mut state = self.shared.state.lock().unwrap();
            let radio = state.computers.iter().find(|s| s.messages.iter().any(|m| m.id == message_id)).map(|s| s.radio.clone());
            let kept = radio.as_ref().map(|r| r.store.file(&id, &file.name)).filter(|k| k.is_file());
            if let Some(kept) = kept {
                state.files.insert(id, DeskVideo::Here { path: kept.display().to_string() });
                drop(state);
                self.shared.host.changed();
                return;
            }
            if matches!(state.files.get(&id), Some(DeskVideo::Loading { .. })) {
                return;
            }
            let Some(radio) = radio else {
                state.files.insert(id, DeskVideo::Failed { why: RadioError::gone("file").said() });
                drop(state);
                self.shared.host.changed();
                return;
            };
            state.files.insert(id.clone(), DeskVideo::Loading { got: 0.0 });
            radio
        };
        self.shared.host.changed();
        let shared = self.shared.clone();
        thread::spawn(move || {
            let last_told = Mutex::new(std::time::Instant::now());
            let step = |got: u64| {
                let part = if file.bytes == 0 { 0.0 } else { (got as f64 / file.bytes as f64).min(1.0) };
                shared.state.lock().unwrap().files.insert(id.clone(), DeskVideo::Loading { got: part });
                // the screen is told a few times a second at most, however fast the parts land
                let mut told = last_told.lock().unwrap();
                if told.elapsed() > Duration::from_millis(250) {
                    *told = std::time::Instant::now();
                    drop(told);
                    shared.host.changed();
                }
            };
            let got = match radio.file(&id, &file.name, file.bytes, step) {
                Ok(path) => DeskVideo::Here { path },
                Err(e) => DeskVideo::Failed { why: e.said() },
            };
            shared.state.lock().unwrap().files.insert(id, got);
            shared.host.changed();
        });
    }
    /// For each computer: how it can be reached, or not, through the relay and at its own address on the
    /// network the phone is on, and which way is in use. From what this phone has seen itself; nothing is asked
    /// of anyone to make it.
    pub fn reach(&self) -> Vec<DeskReach> {
        let radios = self.shared.state.lock().unwrap().named_radios();
        radios
            .into_iter()
            .map(|(computer, radio)| {
                let (relay, near, now) = radio.reach();
                DeskReach { id: computer.id, computer_name: computer.name, relay, near, now }
            })
            .collect()
    }
    /// What to copy when something is wrong with the connection: for each computer, every request that failed
    /// lately and every try at sending something he said, with the time, the way it went, how it ended and how
    /// long it took; and what became of the latest notifications, from the folder the host shares with what
    /// opens them (`notices`). Nothing that he or an agent said is in it, and no key or address. It is made on
    /// this device from what this device kept, and goes nowhere unless he pastes it somewhere.
    pub fn diagnostics(&self, notices: Option<Arc<crate::SharedFolder>>) -> String {
        let radios = self.shared.state.lock().unwrap().named_radios();
        let mut out = vec![format!("airband {} connection record", env!("CARGO_PKG_VERSION"))];
        for (computer, radio) in radios {
            let trail = radio.link_trail();
            out.push(String::new());
            out.push(computer.name);
            if trail.is_empty() {
                out.push("nothing has failed".into());
            }
            out.extend(trail);
            // what the computer is told in passing (he heard this, he saw that) and did not get
            let lost = radio.lost();
            if !lost.is_empty() {
                out.push(format!("told in passing and not delivered, since the app was opened: {}", lost.iter().map(|(what, n)| format!("{what} {n}")).collect::<Vec<_>>().join(", ")));
            }
        }
        let timings = self.shared.chooser.timings.lines();
        if !timings.is_empty() {
            out.push(String::new());
            out.push(format!("models on {}", self.shared.chooser.kind().this()));
            out.extend(timings);
        }
        if let Some(folder) = notices {
            out.push(String::new());
            out.push("notifications".into());
            let lines = folder.notice_lines();
            if lines.is_empty() {
                out.push("none has come since this was last installed".into());
            }
            out.extend(lines);
        }
        out.join("\n")
    }
}

/// Where a video he plays comes from.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum VideoFrom {
    /// This file on the phone.
    Phone(String),
    /// His computer: it is not on the phone.
    Computer,
}
/// Where `video` plays from: the file it says is on the phone, else the one kept at `kept` (fetched since),
/// when either is there; else his computer.
pub(super) fn video_from(video: &ChatVideo, kept: Option<&std::path::Path>) -> VideoFrom {
    let here = video.on_phone.as_deref().map(std::path::Path::new).into_iter().chain(kept).find(|f| f.is_file());
    here.map_or(VideoFrom::Computer, |f| VideoFrom::Phone(f.display().to_string()))
}
