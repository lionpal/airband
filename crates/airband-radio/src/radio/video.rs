//! A video in the chat, to play: the one he sent from this phone, kept, or streamed/fetched from his computer
//! in parts and kept the same way. A file an agent sent him is fetched and kept the same way, to open.
use super::*;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Condvar;

/// How many parts of a video are asked for at once: each is a round trip to his computer and back.
const AT_ONCE: usize = 6;
/// Maximum bytes returned by a single [`Radio::video_slice`] call.
const MAX_SLICE: u64 = 4 * airband_core::radio::PICTURE_PART as u64;
/// Maximum number of partially-streamed videos kept open at once per computer.
const OPEN_STREAMS_MOST: usize = 8;

/// Active streaming caches for videos on one computer, keyed by video id.
#[derive(Default)]
pub(crate) struct VideoStreams {
    open: Mutex<HashMap<String, Arc<VideoStream>>>,
}

impl VideoStreams {
    fn get_or_open(&self, id: &str, known_bytes: u64, kept: &std::path::Path) -> Arc<VideoStream> {
        let mut map = self.open.lock().unwrap();
        if let Some(existing) = map.get(id) {
            return existing.clone();
        }
        // Evict completed or oldest idle streams if the cache map grows past its cap.
        if map.len() >= OPEN_STREAMS_MOST {
            map.retain(|_, s| s.inner.lock().unwrap().completed.is_none());
            if map.len() >= OPEN_STREAMS_MOST
                && let Some(evict) = map.keys().next().cloned()
                && let Some(old) = map.remove(&evict)
            {
                old.cancel();
            }
        }
        let stream_path = airband_io::files::beside(kept, ".stream");
        // Discard any leftover partial stream from a previous launch because our chunk bitmap starts empty.
        airband_io::files::remove(&stream_path).ok();
        let stream = Arc::new(VideoStream {
            id: id.to_string(),
            kept: kept.to_path_buf(),
            stream_path,
            inner: Mutex::new(StreamInner {
                total: (known_bytes > 0).then_some(known_bytes),
                have: HashSet::new(),
                in_flight: HashSet::new(),
                last_err: HashMap::new(),
                step: 0,
                file: None,
                completed: None,
                cancelled: false,
                backfill: false,
            }),
            ready: Condvar::new(),
        });
        map.insert(id.to_string(), stream.clone());
        stream
    }

    pub(crate) fn cancel(&self, id: &str) {
        if let Some(stream) = self.open.lock().unwrap().get(id).cloned() {
            stream.cancel();
        }
    }

    fn finish_if_complete(&self, id: &str) {
        let mut map = self.open.lock().unwrap();
        if map.get(id).is_some_and(|s| s.inner.lock().unwrap().completed.is_some()) {
            map.remove(id);
        }
    }

    pub(crate) fn complete_from_kept(&self, id: &str, kept: &std::path::Path) {
        let removed = self.open.lock().unwrap().remove(id);
        if let Some(stream) = removed {
            let mut inner = stream.inner.lock().unwrap();
            inner.file.take();
            inner.completed = Some(kept.display().to_string());
            inner.step += 1;
            stream.ready.notify_all();
            drop(inner);
            airband_io::files::remove(&stream.stream_path).ok();
        }
    }
}

struct VideoStream {
    id: String,
    kept: PathBuf,
    stream_path: PathBuf,
    inner: Mutex<StreamInner>,
    ready: Condvar,
}

struct StreamInner {
    total: Option<u64>,
    have: HashSet<u64>,
    in_flight: HashSet<u64>,
    last_err: HashMap<u64, (u64, RadioError)>,
    step: u64,
    file: Option<std::fs::File>,
    completed: Option<String>,
    cancelled: bool,
    backfill: bool,
}

impl VideoStream {
    fn cancel(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.cancelled = true;
        self.ready.notify_all();
    }

    fn total_chunks(total: u64) -> u64 {
        let part = airband_core::radio::PICTURE_PART as u64;
        if total == 0 { 0 } else { total.div_ceil(part) }
    }

    fn read_from_kept(&self, offset: u64, length: u32, device: DeviceKind) -> Result<crate::desk::DeskVideoSlice, RadioError> {
        let unread = |_| RadioError::here("read that video", device);
        let total = airband_io::files::metadata(&self.kept).map_err(unread)?.len();
        let cached_path = Some(self.kept.display().to_string());
        if offset >= total || length == 0 {
            return Ok(crate::desk::DeskVideoSlice { data: Vec::new(), total, cached_path });
        }
        let want = u64::from(length).min(total - offset).min(MAX_SLICE);
        let data = airband_io::files::read_part(&self.kept, offset, want).map_err(unread)?;
        Ok(crate::desk::DeskVideoSlice { data, total, cached_path })
    }

    fn fetch_chunk(self: &Arc<Self>, radio: &Arc<Radio>, chunk: u64) -> Result<(), RadioError> {
        let part = airband_core::radio::PICTURE_PART as u64;
        let start = chunk.saturating_mul(part);
        let from = u32::try_from(start).map_err(|_| crate::choices::told("That video is too large to stream."))?;
        let fetched = radio.link.call::<at::Video>(Some(&self.id), &wire::PartQuery { from }, &Nothing {}).map_err(RadioError::from);
        let answer = match fetched {
            Ok(a) => a,
            Err(e) => {
                self.finish_chunk_err(chunk, &e);
                return Err(e);
            }
        };
        let Some(data) = airband_core::encode::unbase64(&answer.data) else {
            let err = crate::choices::told("Your computer sent a video that could not be read.");
            self.finish_chunk_err(chunk, &err);
            return Err(err);
        };
        if u64::from(answer.next) != start + data.len() as u64 || (!answer.done && data.len() as u64 != part) {
            let err = crate::choices::told("Your computer sent only part of that video.");
            self.finish_chunk_err(chunk, &err);
            return Err(err);
        }
        let discovered_total = answer.total.or_else(|| answer.done.then_some(u64::from(answer.next)));
        if let Err(err) = self.store_chunk(radio, chunk, start, &data, discovered_total) {
            self.finish_chunk_err(chunk, &err);
            return Err(err);
        }
        Ok(())
    }

    fn store_chunk(&self, radio: &Arc<Radio>, chunk: u64, start: u64, data: &[u8], discovered_total: Option<u64>) -> Result<(), RadioError> {
        let unkept = |_| RadioError::here("keep that video", radio.host.device_kind());
        let mut inner = self.inner.lock().unwrap();
        if let Some(total) = discovered_total {
            inner.total = Some(total);
        }
        if inner.completed.is_some() {
            inner.in_flight.remove(&chunk);
            inner.step += 1;
            self.ready.notify_all();
            return Ok(());
        }
        if !data.is_empty() {
            if inner.file.is_none() {
                airband_io::files::make_folder(&radio.store.videos()).map_err(unkept)?;
                inner.file = Some(airband_io::files::for_random_access(&self.stream_path).map_err(unkept)?);
            }
            if let Some(file) = inner.file.as_mut() {
                file.seek(SeekFrom::Start(start)).map_err(unkept)?;
                file.write_all(data).map_err(unkept)?;
            }
        }
        if inner.total.is_none_or(|t| t > 0 && chunk < Self::total_chunks(t)) {
            inner.have.insert(chunk);
        }
        inner.in_flight.remove(&chunk);
        inner.last_err.remove(&chunk);
        inner.step += 1;
        // Promote the completed stream file into the permanent cache once every chunk has landed.
        if let Some(total) = inner.total
            && total > 0
            && inner.have.len() as u64 >= Self::total_chunks(total)
        {
            if let Some(mut file) = inner.file.take() {
                file.flush().ok();
            }
            if airband_io::files::move_to(&self.stream_path, &self.kept).is_ok() || self.kept.is_file() {
                radio.store.prune_videos(Some(&self.kept));
                inner.completed = Some(self.kept.display().to_string());
            } else {
                inner.file = airband_io::files::for_random_access(&self.stream_path).ok();
            }
        }
        self.ready.notify_all();
        Ok(())
    }

    fn finish_chunk_err(&self, chunk: u64, err: &RadioError) {
        let mut inner = self.inner.lock().unwrap();
        inner.in_flight.remove(&chunk);
        inner.step += 1;
        let step = inner.step;
        inner.last_err.insert(chunk, (step, clone_error(err)));
        self.ready.notify_all();
    }

    fn spawn_prefetch(self: &Arc<Self>, radio: &Arc<Radio>, from_chunk: u64) {
        let to_spawn: Vec<u64> = {
            let mut inner = self.inner.lock().unwrap();
            if inner.cancelled || inner.completed.is_some() {
                return;
            }
            let Some(total) = inner.total else { return };
            let limit = Self::total_chunks(total);
            let start = from_chunk.min(limit);
            let end = start.saturating_add(AT_ONCE as u64).min(limit);
            let mut out = Vec::new();
            for c in start..end {
                if inner.in_flight.len() >= AT_ONCE {
                    break;
                }
                if !inner.have.contains(&c) && !inner.in_flight.contains(&c) {
                    inner.in_flight.insert(c);
                    out.push(c);
                }
            }
            // Once everything from `start` through EOF is already present or in flight (playback is near the end),
            // backfill any skipped earlier chunks so the stream promotes cleanly to the permanent disk cache.
            if (start..limit).all(|c| inner.have.contains(&c) || inner.in_flight.contains(&c)) {
                inner.backfill = true;
                for c in 0..start {
                    if inner.in_flight.len() >= AT_ONCE {
                        break;
                    }
                    if !inner.have.contains(&c) && !inner.in_flight.contains(&c) {
                        inner.in_flight.insert(c);
                        out.push(c);
                    }
                }
            }
            out
        };
        self.spawn_prefetch_chunks(radio, to_spawn);
    }

    fn spawn_prefetch_chunks(self: &Arc<Self>, radio: &Arc<Radio>, chunks: Vec<u64>) {
        for chunk in chunks {
            let stream = self.clone();
            let radio = radio.clone();
            thread::spawn(move || {
                let ok = stream.fetch_chunk(&radio, chunk).is_ok();
                radio.video_streams.finish_if_complete(&stream.id);
                if ok {
                    stream.continue_backfill(&radio);
                }
            });
        }
    }

    /// Once playback has reached the end of the file (`backfill == true`), keep filling any remaining skipped
    /// holes across `0..limit` up to `AT_ONCE` in flight until the full file promotes to disk or is cancelled.
    fn continue_backfill(self: &Arc<Self>, radio: &Arc<Radio>) {
        let to_spawn: Vec<u64> = {
            let mut inner = self.inner.lock().unwrap();
            if inner.cancelled || inner.completed.is_some() || !inner.backfill {
                return;
            }
            let Some(total) = inner.total else { return };
            let limit = Self::total_chunks(total);
            let mut out = Vec::new();
            for c in 0..limit {
                if inner.in_flight.len() >= AT_ONCE {
                    break;
                }
                if !inner.have.contains(&c) && !inner.in_flight.contains(&c) {
                    inner.in_flight.insert(c);
                    out.push(c);
                }
            }
            out
        };
        self.spawn_prefetch_chunks(radio, to_spawn);
    }

    fn read_slice(self: &Arc<Self>, radio: &Arc<Radio>, offset: u64, length: u32) -> Result<crate::desk::DeskVideoSlice, RadioError> {
        let part = airband_core::radio::PICTURE_PART as u64;
        let device = radio.host.device_kind();
        let unread = |_| RadioError::here("read that video", device);
        let first_chunk = offset / part;

        enum Need {
            FetchSelf,
            HaveIt,
        }

        // Fast-check or ensure `first_chunk` is present (and total length is known).
        loop {
            let action = {
                let mut inner = self.inner.lock().unwrap();
                if inner.completed.is_some() {
                    drop(inner);
                    return self.read_from_kept(offset, length, device);
                }
                inner.cancelled = false;
                if let Some(total) = inner.total
                    && (offset >= total || (length == 0 && total > 0))
                {
                    return Ok(crate::desk::DeskVideoSlice { data: Vec::new(), total, cached_path: inner.completed.clone() });
                }
                if inner.have.contains(&first_chunk) && inner.total.is_some() {
                    Need::HaveIt
                } else if inner.in_flight.contains(&first_chunk) {
                    let wait_step = inner.step;
                    let inner = self.ready.wait(inner).unwrap();
                    if inner.completed.is_some() {
                        drop(inner);
                        return self.read_from_kept(offset, length, device);
                    }
                    if !inner.have.contains(&first_chunk) && !inner.in_flight.contains(&first_chunk) {
                        if let Some((err_step, err)) = inner.last_err.get(&first_chunk)
                            && *err_step > wait_step
                        {
                            return Err(clone_error(err));
                        }
                        if inner.cancelled {
                            return Err(RadioError::Offline);
                        }
                    }
                    continue;
                } else {
                    inner.in_flight.insert(first_chunk);
                    Need::FetchSelf
                }
            };
            match action {
                Need::FetchSelf => {
                    // Kick off parallel read-ahead while we fetch `first_chunk` on this thread.
                    self.spawn_prefetch(radio, first_chunk + 1);
                    self.fetch_chunk(radio, first_chunk)?;
                    radio.video_streams.finish_if_complete(&self.id);
                    break;
                }
                Need::HaveIt => break,
            }
        }

        // Now `first_chunk` is on disk (or complete) and `total` is known. Keep read-ahead full.
        self.spawn_prefetch(radio, first_chunk + 1);

        let mut inner = self.inner.lock().unwrap();
        if inner.completed.is_some() {
            drop(inner);
            return self.read_from_kept(offset, length, device);
        }
        let total = inner.total.unwrap_or(0);
        if offset >= total || length == 0 {
            return Ok(crate::desk::DeskVideoSlice { data: Vec::new(), total, cached_path: inner.completed.clone() });
        }
        let want = u64::from(length).min(total - offset).min(MAX_SLICE);
        // Return the longest contiguous prefix starting at `offset` that is already on disk
        // (always at least the remainder of `first_chunk`, plus any already-prefetched following chunks).
        let mut avail_end = ((first_chunk + 1) * part).min(total);
        let target_end = offset + want;
        let mut next_chunk = first_chunk + 1;
        while avail_end < target_end && inner.have.contains(&next_chunk) {
            avail_end = ((next_chunk + 1) * part).min(total);
            next_chunk += 1;
        }
        let take = (avail_end.min(target_end) - offset) as usize;
        let mut data = vec![0u8; take];
        if let Some(file) = inner.file.as_mut() {
            file.seek(SeekFrom::Start(offset)).map_err(unread)?;
            file.read_exact(&mut data).map_err(unread)?;
        } else {
            return Err(RadioError::here("read that video", device));
        }
        Ok(crate::desk::DeskVideoSlice { data, total, cached_path: inner.completed.clone() })
    }
}

fn clone_error(err: &RadioError) -> RadioError {
    match err {
        RadioError::BadLink { reason } => RadioError::BadLink { reason: reason.clone() },
        RadioError::Offline => RadioError::Offline,
        RadioError::Told { reason } => RadioError::Told { reason: reason.clone() },
        RadioError::Trouble { reason } => RadioError::Trouble { reason: reason.clone() },
    }
}

impl Radio {
    /// Keep a video he is sending from this phone, under its id on his computer, so it plays from here without
    /// being fetched back. Nothing when it could not be kept: it is fetched when he plays it.
    pub(crate) fn keep_video(&self, id: &str, file: &str) -> Option<String> {
        let kept = self.store.video(id);
        if !kept.is_file() {
            airband_io::files::make_folder(&self.store.videos()).ok()?;
            airband_io::files::copy(std::path::Path::new(file), &kept).ok()?;
            self.store.prune_videos(Some(&kept));
        }
        Some(kept.display().to_string())
    }

    /// Read a byte range of a video for streaming playback, fetching only the required 120 KiB chunk(s) on demand
    /// with parallel read-ahead, and promoting the file to the permanent disk cache once every chunk has landed.
    /// Blocks: call it off the main thread.
    pub(crate) fn video_slice(self: &Arc<Self>, id: &str, bytes: u64, offset: u64, length: u32) -> Result<crate::desk::DeskVideoSlice, RadioError> {
        if !airband_core::encode::is_hex(id, 1..=128) {
            return Err(RadioError::gone("video"));
        }
        let kept = self.store.video(id);
        if kept.is_file() {
            self.video_streams.complete_from_kept(id, &kept);
            let unread = |_| RadioError::here("read that video", self.host.device_kind());
            let total = airband_io::files::metadata(&kept).map_err(unread)?.len();
            let cached_path = Some(kept.display().to_string());
            if offset >= total || length == 0 {
                return Ok(crate::desk::DeskVideoSlice { data: Vec::new(), total, cached_path });
            }
            let want = u64::from(length).min(total - offset).min(MAX_SLICE);
            let data = airband_io::files::read_part(&kept, offset, want).map_err(unread)?;
            return Ok(crate::desk::DeskVideoSlice { data, total, cached_path });
        }
        let stream = self.video_streams.get_or_open(id, bytes, &kept);
        stream.read_slice(self, offset, length)
    }

    /// Stop background read-ahead for a video stream (for example, when the viewer closes).
    pub(crate) fn cancel_video_stream(&self, id: &str) {
        self.video_streams.cancel(id);
    }

    /// The video with this id on his computer, `bytes` long, as a file on the phone: the one kept here, or
    /// fetched from the tower in parts now and kept. `got` is told how much of it has come after each part.
    /// Blocks: call it off the main thread.
    pub(crate) fn video(&self, id: &str, bytes: u64, got: impl FnMut(u64)) -> Result<String, RadioError> {
        // an id is the hex the phone gave the file it sent: anything else names no video there
        if !airband_core::encode::is_hex(id, 1..=128) {
            return Err(RadioError::gone("video"));
        }
        let kept = self.store.video(id);
        if kept.is_file() {
            return Ok(kept.display().to_string());
        }
        airband_io::files::make_folder(&self.store.videos()).map_err(|_| RadioError::here("keep that video", self.host.device_kind()))?;
        self.fetch::<at::Video>(id, bytes, &kept, "video", got)?;
        self.video_streams.complete_from_kept(id, &kept);
        self.store.prune_videos(Some(&kept));
        Ok(kept.display().to_string())
    }

    /// A file an agent sent him, with this id on his computer and this name, `bytes` long, as a file on the
    /// phone to open: the one kept here, or fetched from the tower in parts now and kept, as a video is.
    /// Blocks: call it off the main thread.
    pub(crate) fn file(&self, id: &str, name: &str, bytes: u64, got: impl FnMut(u64)) -> Result<String, RadioError> {
        if !airband_core::encode::is_hex(id, 1..=128) {
            return Err(RadioError::gone("file"));
        }
        let kept = self.store.file(id, name);
        if kept.is_file() {
            return Ok(kept.display().to_string());
        }
        airband_io::files::make_folder(&self.store.files()).map_err(|_| RadioError::here("keep that file", self.host.device_kind()))?;
        self.fetch::<at::File>(id, bytes, &kept, "file", got)?;
        self.store.prune_files(Some(&kept));
        Ok(kept.display().to_string())
    }

    /// Fetch what route `E` has under `id`, `bytes` long, in parts, into `kept`: written beside it first, and put
    /// in its place only once all of it has come. `what` names it in what he is told.
    fn fetch<E>(&self, id: &str, bytes: u64, kept: &std::path::Path, what: &str, got: impl FnMut(u64)) -> Result<(), RadioError>
    where
        E: airband_core::wire::Endpoint<Query = wire::PartQuery, Body = Nothing, Answer = airband_core::radio::PicturePart>,
    {
        self.fetch_after::<E>(id, bytes, None, kept, what, got)
    }

    /// [`Radio::fetch`], with the first part already come when there is one (`first`, its bytes), so the rest is
    /// asked for from where it ends.
    pub(super) fn fetch_after<E>(&self, id: &str, bytes: u64, first: Option<&[u8]>, kept: &std::path::Path, what: &str, mut got: impl FnMut(u64)) -> Result<(), RadioError>
    where
        E: airband_core::wire::Endpoint<Query = wire::PartQuery, Body = Nothing, Answer = airband_core::radio::PicturePart>,
    {
        let unkept = |_| RadioError::here(&format!("keep that {what}"), self.host.device_kind());
        let partial = airband_io::files::beside(kept, ".part");
        let mut out = airband_io::files::for_writing(&partial).map_err(unkept)?;
        let part = airband_core::radio::PICTURE_PART as u64;
        let mut from = 0u64;
        if let Some(first) = first {
            if let Err(e) = std::io::Write::write_all(&mut out, first) {
                drop(out);
                airband_io::files::remove(&partial).ok();
                return Err(unkept(e));
            }
            from = first.len() as u64;
        }
        let fetched = 'parts: loop {
            // the next few parts at once, the first always, then those inside what the tower said its length is
            let starts: Vec<u64> = (0..AT_ONCE as u64).map(|k| from + k * part).filter(|s| *s == from || *s < bytes).collect();
            let parts: Vec<Result<airband_core::radio::PicturePart, RadioError>> = thread::scope(|scope| {
                let asks: Vec<_> = starts.iter().map(|s| scope.spawn(move || self.link.call::<E>(Some(id), &wire::PartQuery { from: *s as u32 }, &Nothing {}).map_err(RadioError::from))).collect();
                asks.into_iter().map(|a| a.join().unwrap_or_else(|_| Err(RadioError::here(&format!("fetch that {what}"), self.host.device_kind())))).collect()
            });
            for (start, answer) in starts.into_iter().zip(parts) {
                let answer = match answer {
                    Ok(a) => a,
                    Err(e) => break 'parts Err(e),
                };
                let Some(data) = airband_core::encode::unbase64(&answer.data) else { break 'parts Err(crate::choices::told(format!("Your computer sent a {what} that could not be read."))) };
                // a part that does not follow on from the one before, and is not the last, leaves a hole
                if answer.next as u64 != start + data.len() as u64 || (!answer.done && data.len() as u64 != part) {
                    break 'parts Err(crate::choices::told(format!("Your computer sent only part of that {what}.")));
                }
                if std::io::Write::write_all(&mut out, &data).is_err() {
                    break 'parts Err(RadioError::here(&format!("keep that {what}"), self.host.device_kind()));
                }
                from = answer.next as u64;
                got(from);
                if answer.done {
                    break 'parts Ok(());
                }
            }
        };
        drop(out);
        if let Err(e) = fetched {
            airband_io::files::remove(&partial).ok();
            return Err(e);
        }
        airband_io::files::move_to(&partial, kept).map_err(unkept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{Asked, LinkError, Transport, Way};
    use airband_core::wire::Endpoint;
    use std::sync::atomic::AtomicBool;

    struct FakeVideoTower {
        bytes: Vec<u8>,
        asked: Mutex<Vec<u64>>,
        fail: AtomicBool,
    }

    impl Transport for FakeVideoTower {
        fn exchange(&self, asked: Asked) -> Result<(u16, Value), LinkError> {
            if asked.endpoint != at::Video::PATH {
                return Err(LinkError::Unreachable(Way::Near));
            }
            if self.fail.load(Ordering::SeqCst) {
                return Err(LinkError::Unreachable(Way::Near));
            }
            let from = asked.query.get("from").and_then(Value::as_u64).unwrap_or(0) as usize;
            self.asked.lock().unwrap().push(from as u64);
            let part = airband_core::radio::PICTURE_PART;
            let end = (from + part).min(self.bytes.len());
            let slice = &self.bytes[from..end];
            let body = airband_core::radio::PicturePart {
                data: airband_core::encode::base64(slice),
                next: end as u32,
                done: end >= self.bytes.len(),
                total: Some(self.bytes.len() as u64),
            };
            Ok((200, serde_json::to_value(body).unwrap()))
        }
    }

    struct SilentHost;
    impl Microphone for SilentHost {}
    impl Speaker for SilentHost {}
    impl Screen for SilentHost {
        fn status(&self, _: RadioStatus) {}
        fn hearing(&self, _: String) {}
        fn told(&self, _: String) {}
        fn outbox(&self, _: Vec<Outgoing>, _: Option<crate::Note>) {}
        fn unplaced(&self, _: Outgoing, _: Option<String>, _: Vec<String>) {}
    }
    impl Engine for SilentHost {}
    impl Typed for SilentHost {}

    fn test_radio(transport: Arc<dyn Transport>) -> (Arc<Radio>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("airband-vstream-{}", random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let host: Arc<dyn RadioHost> = Arc::new(SilentHost);
        let kept = Kept::open(&dir.display().to_string(), host.clone());
        let radio = Radio::start_with("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=Mac".into(), host, Arc::new(Senses::default()), kept, Some(transport)).unwrap();
        (radio, dir)
    }

    #[test]
    fn streaming_reads_random_ranges_and_promotes_to_cache_when_complete() {
        let part = airband_core::radio::PICTURE_PART;
        // 3.5 chunks (~430 KiB) with unique pattern per byte
        let total = part * 3 + 50_000;
        let payload: Vec<u8> = (0..total).map(|i| ((i * 31 + 7) % 251) as u8).collect();
        let tower = Arc::new(FakeVideoTower { bytes: payload.clone(), asked: Mutex::new(Vec::new()), fail: AtomicBool::new(false) });
        let (radio, dir) = test_radio(tower.clone());
        let id = "a1b2c3d4e5f6";

        // 1. Fast-start header probe: reads 16 bytes at offset 0 without waiting for the whole file
        let head = radio.video_slice(id, total as u64, 0, 16).unwrap();
        assert_eq!(head.total, total as u64);
        assert_eq!(head.data, payload[0..16]);

        // 2. Random-access seek to trailing moov bytes (unaligned offset near end)
        let tail_off = (total - 1024) as u64;
        let tail = radio.video_slice(id, total as u64, tail_off, 1024).unwrap();
        assert_eq!(tail.data, payload[total - 1024..total]);

        // 3. Sequential streaming through the whole file reconstructs every byte and promotes to disk cache
        let mut cursor = 0u64;
        let mut out = Vec::with_capacity(total);
        let mut cached = None;
        while cursor < total as u64 {
            let slice = radio.video_slice(id, total as u64, cursor, (part * 2) as u32).unwrap();
            assert!(!slice.data.is_empty());
            out.extend_from_slice(&slice.data);
            cursor += slice.data.len() as u64;
            if slice.cached_path.is_some() {
                cached = slice.cached_path;
            }
        }
        assert_eq!(out, payload);
        let cached_path = cached.expect("completed stream should promote to permanent cache");
        assert_eq!(std::fs::read(&cached_path).unwrap(), payload);
        assert!(!airband_io::files::beside(std::path::Path::new(&cached_path), ".stream").exists());

        // 4. Subsequent reads hit the cached disk file with zero network requests
        let asks_before = tower.asked.lock().unwrap().len();
        let again = radio.video_slice(id, total as u64, 12345, 4096).unwrap();
        assert_eq!(again.data, payload[12345..12345 + 4096]);
        assert_eq!(again.cached_path.as_deref(), Some(cached_path.as_str()));
        assert_eq!(tower.asked.lock().unwrap().len(), asks_before);

        radio.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn streaming_error_recovers_cleanly_on_retry() {
        let payload = vec![0x42u8; 64_000];
        let tower = Arc::new(FakeVideoTower { bytes: payload.clone(), asked: Mutex::new(Vec::new()), fail: AtomicBool::new(true) });
        let (radio, dir) = test_radio(tower.clone());
        let id = "deadbeef1234";

        assert!(matches!(radio.video_slice(id, payload.len() as u64, 0, 1024), Err(RadioError::Offline)));
        tower.fail.store(false, Ordering::SeqCst);
        let ok = radio.video_slice(id, payload.len() as u64, 0, 1024).unwrap();
        assert_eq!(ok.data, payload[0..1024]);
        assert_eq!(ok.total, payload.len() as u64);

        radio.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn streaming_backfills_skipped_holes_near_end_and_promotes_to_cache() {
        let part = airband_core::radio::PICTURE_PART;
        // 10 chunks (~1.2 MiB) so jumping near the end leaves skipped earlier chunks that must backfill.
        let total = part * 9 + 40_000;
        let payload: Vec<u8> = (0..total).map(|i| ((i * 17 + 3) % 251) as u8).collect();
        let tower = Arc::new(FakeVideoTower { bytes: payload.clone(), asked: Mutex::new(Vec::new()), fail: AtomicBool::new(false) });
        let (radio, dir) = test_radio(tower.clone());
        let id = "feedface1234";

        // Jump straight to the last chunk without reading chunks 0..8 first.
        let last_off = (part * 9) as u64;
        let tail = radio.video_slice(id, total as u64, last_off, 1024).unwrap();
        assert_eq!(tail.data, payload[part * 9..part * 9 + 1024]);

        // Background backfill should pull chunks 0..8 and promote the file to permanent cache.
        let kept = radio.store.video(id);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !kept.is_file() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(kept.is_file(), "skipped holes should backfill and promote stream to permanent cache");
        assert_eq!(std::fs::read(&kept).unwrap(), payload);

        // Next read returns cached_path with zero additional network calls.
        let asks_before = tower.asked.lock().unwrap().len();
        let replay = radio.video_slice(id, total as u64, 0, 2048).unwrap();
        assert_eq!(replay.data, payload[0..2048]);
        assert_eq!(replay.cached_path.as_deref(), Some(kept.display().to_string().as_str()));
        assert_eq!(tower.asked.lock().unwrap().len(), asks_before);

        radio.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn full_download_completes_and_cleans_up_active_stream() {
        let part = airband_core::radio::PICTURE_PART;
        let total = part * 3 + 10_000;
        let payload: Vec<u8> = (0..total).map(|i| ((i * 13 + 5) % 251) as u8).collect();
        let tower = Arc::new(FakeVideoTower { bytes: payload.clone(), asked: Mutex::new(Vec::new()), fail: AtomicBool::new(false) });
        let (radio, dir) = test_radio(tower.clone());
        let id = "cafe01234567";

        let _ = radio.video_slice(id, total as u64, 0, 16).unwrap();
        let path = radio.video(id, total as u64, |_| {}).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), payload);
        assert!(!airband_io::files::beside(std::path::Path::new(&path), ".stream").exists());

        let asks_before = tower.asked.lock().unwrap().len();
        let slice = radio.video_slice(id, total as u64, 512, 1024).unwrap();
        assert_eq!(slice.data, payload[512..1536]);
        assert_eq!(slice.cached_path.as_deref(), Some(path.as_str()));
        assert_eq!(tower.asked.lock().unwrap().len(), asks_before);

        radio.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
