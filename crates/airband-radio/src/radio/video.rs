//! A video in the chat, to play: the one he sent from this phone, kept, or fetched from his computer in parts
//! and kept the same way. A file an agent sent him is fetched and kept the same way, to open.
use super::*;

/// How many parts of a video are asked for at once: each is a round trip to his computer and back.
const AT_ONCE: usize = 6;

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
