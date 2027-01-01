//! Files he attaches from the radio: a photo, a video. They arrive in parts (one sealed message through a relay
//! carries about 250 KB) and are kept in a folder of the tower's own on this computer, where any agent can open
//! them by path. There is no limit on size from the model's side, because the model is handed a path, not the
//! bytes. A video cannot be watched by an agent, so a frame a second is pulled out beside it, with the program the
//! frames row names, when that program is here.
//!
//! A radio can write only here, only under names the tower makes safe, and only so much.
#![expect(clippy::disallowed_methods, reason = "writes each part where it belongs in a file still arriving: airband_io writes files whole")]
use super::*;
use airband_core::radio::AttachmentPart;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The most one file may be: the radio protocol's rule, which the phone keeps to before sending.
const MOST: u64 = airband_core::radio::rules::ATTACHMENT_MOST;
/// How many frames are pulled from a video, one a second from its start.
const FRAMES: usize = 30;
/// Attachments older than this are cleared when the tower starts.
const ATTACHMENTS_KEPT_FOR: Duration = Duration::from_secs(14 * 86_400);
/// The longest a kept file's name may be, in characters: its end, which has its kind.
const NAME_LONGEST: usize = 80;

fn root() -> PathBuf {
    config::dir().join("attachments")
}
pub(super) fn hex(id: &str) -> bool {
    airband_core::encode::is_hex(id, 8..=40)
}
/// A file name that cannot leave its folder or surprise a shell: letters, digits, dot, dash and underscore.
pub(super) fn safe(name: &str) -> String {
    let base = std::path::Path::new(name).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let clean: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '-' }).collect();
    let clean = clean.trim_matches(['.', '-']).to_string();
    if clean.is_empty() { "file".into() } else { clean.chars().rev().take(NAME_LONGEST).collect::<String>().chars().rev().collect() }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum What {
    Image,
    Video,
    Other,
}
/// What a file is, by what its own first bytes say it is. Its name says nothing.
pub(super) fn what(path: &Path) -> What {
    match infer::get_from_path(path).ok().flatten().map(|kind| kind.matcher_type()) {
        Some(infer::MatcherType::Image) => What::Image,
        Some(infer::MatcherType::Video) => What::Video,
        _ => What::Other,
    }
}

/// The files he attaches, as the tower keeps them while it runs: in their folder, each file's record of what has
/// come read and written by one part at a time, and the videos whose frames are being pulled out now.
pub(super) struct Attachments {
    root: PathBuf,
    /// Held while one file's record of what has come is read and written.
    got: Mutex<()>,
    /// The videos whose frames are being pulled out now, by folder: each is told when its program has ended, so
    /// a message that carries one waits for exactly that, never a guess at how long it takes.
    making: Mutex<Vec<(PathBuf, tokio::sync::watch::Receiver<bool>)>>,
    /// The processes that pull the frames out.
    procs: Arc<dyn edges::procs::Procs + Send>,
}

impl Attachments {
    /// The tower's own, in its folder on this computer.
    pub(super) fn new(procs: Arc<dyn edges::procs::Procs + Send>) -> Arc<Attachments> {
        Attachments::at(root(), procs)
    }

    /// Kept in the folder `root`.
    fn at(root: PathBuf, procs: Arc<dyn edges::procs::Procs + Send>) -> Arc<Attachments> {
        Arc::new(Attachments { root, got: Mutex::new(()), making: Mutex::new(Vec::new()), procs })
    }

    /// One part of a file. Answers with how many bytes the tower now has, which is where the next part starts; a
    /// part sent again (its answer was lost) lands in the same place. The file is called what the first part to
    /// come says, made safe, and written down beside it: every later part goes into that one file, whatever name
    /// it carries.
    pub(super) fn take(self: &Arc<Self>, part: AttachmentPart) -> Result<u64, String> {
        let root = &self.root;
        if !hex(&part.id) {
            return Err("not an attachment id".into());
        }
        let dir = root.join(&part.id);
        airband_io::files::make_folder(&dir).map_err(|e| e.to_string())?;
        let name = {
            let _guard = crate::lock::held(&self.got);
            let named = dir.join(".name");
            match airband_io::files::read_text(&named) {
                Ok(Some(name)) if !name.is_empty() => name,
                _ => {
                    let name = safe(&part.name);
                    airband_io::files::write_atomic(&named, &name).map_err(|e| e.to_string())?;
                    name
                }
            }
        };
        let path = dir.join(name);
        let bytes = airband_core::encode::unbase64(&part.data).ok_or("that part could not be read")?;
        // where this part ends, as a number that cannot wrap round: a part said to start past any file's end is refused
        let end = part.from.checked_add(bytes.len() as u64).ok_or("a part runs past the end of the file")?;
        let mut file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path).map_err(|e| e.to_string())?;
        if end > MOST || part.total > MOST {
            if let Err(e) = airband_io::files::remove_folder(&dir) {
                log(format!("a file too large to take could not be cleared away ({e})"));
            }
            return Err("that file is too large".into());
        }
        // The radio says how long the file is, and its parts come in any order, several at once. Each is written where
        // it belongs, and what has come is kept beside the file until all of it has. Whether it is whole, and its mark
        // saying so, are settled under one hold, so a part sent again meanwhile never writes a partial record back.
        if end > part.total {
            return Err("a part runs past the end of the file".into());
        }
        file.seek(SeekFrom::Start(part.from)).map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        let (next, first_whole) = {
            let _guard = crate::lock::held(&self.got);
            // a part sent again after the file was whole: it is whole still, and what came is not counted afresh
            // from a note that went when it was
            if dir.join(".whole").exists() {
                return Ok(part.total);
            }
            let note = dir.join(".got");
            let mut got: Vec<(u64, u64)> = airband_io::files::read_text(&note).ok().flatten().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            got.push((part.from, end));
            got.sort();
            // how far it is whole from the start
            let mut have = 0u64;
            for (from, to) in &got {
                if *from > have {
                    break;
                }
                have = have.max(*to);
            }
            if have >= part.total {
                // the file is named where it is first whole: what is read back is this name, never whatever the folder
                // lists first
                airband_io::files::write_atomic(&dir.join(".whole"), path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).map_err(|e| e.to_string())?;
                airband_io::files::remove(&note).ok();
            } else {
                airband_io::files::write_atomic(&note, serde_json::to_string(&got).unwrap_or_default()).map_err(|e| e.to_string())?;
            }
            (have, have >= part.total)
        };
        if first_whole {
            // its name is his: the log has its size only
            log(format!("he attached a file of {} KB", next / 1024));
            if what(&path) == What::Video {
                self.frames(&path);
            } else {
                airband_io::files::write_atomic(&dir.join(".ready"), "").map_err(|e| e.to_string())?;
            }
        }
        Ok(next)
    }

    /// Pull a frame a second out of a video, beside it, so an agent has something it can look at, with the program
    /// the frames row names. Without it the video is still there and the agent is told to pull frames itself. Its
    /// folder is in `making` until the program has ended and `.ready` says so.
    fn frames(self: &Arc<Self>, video: &Path) -> tokio::sync::watch::Receiver<bool> {
        let (video, dir) = (video.to_path_buf(), video.parent().map(Path::to_path_buf).unwrap_or_default());
        let (done, waiting) = tokio::sync::watch::channel(false);
        crate::lock::held(&self.making).push((dir.clone(), waiting.clone()));
        let kept = self.clone();
        tasks::apart("frames of a video", move || {
            let out = dir.join("frames");
            // each program its rows name is tried in turn; the first that runs and succeeds is the one that did it
            let ran = airband_io::files::make_folder(&out).is_ok()
                && airband_core::catalog::frames_programs().iter().any(|f| kept.procs.run_here(edges::procs::Run::of(&f.program, f.run(&video.display().to_string(), FRAMES, &out.display().to_string()))));
            if !ran && let Err(e) = airband_io::files::remove_folder(&out) {
                // its name is his: never in the log
                log(format!("the frames of a video that could not be read could not be cleared away ({e})"));
            }
            // without its mark the file is never offered to an agent after a restart, so a mark that cannot be made is
            // said; those waiting now are told all the same, since the program has ended
            if let Err(e) = airband_io::files::write_atomic(&dir.join(".ready"), "") {
                log(format!("a video he attached could not be marked ready ({e})"));
            }
            crate::lock::held(&kept.making).retain(|(d, _)| *d != dir);
            done.send(true).ok();
        });
        waiting
    }

    /// Wait until the frames of the video in `dir` are all there: at once when it is marked ready; else until the
    /// program making them ends; else (the tower stopped while they were being made) they are made again, and waited
    /// for. Never a folder half written.
    async fn frames_done(self: &Arc<Self>, dir: &Path, video: &Path) {
        let waiting = {
            let making = crate::lock::held(&self.making);
            if dir.join(".ready").exists() {
                return;
            }
            making.iter().find(|(d, _)| d == dir).map(|(_, w)| w.clone())
        };
        let mut waiting = match waiting {
            Some(w) => w,
            None => {
                airband_io::files::remove_folder(&dir.join("frames")).ok();
                self.frames(video)
            }
        };
        // its sender dropping is its program having ended too
        waiting.wait_for(|done| *done).await.ok();
    }

    /// The file behind an id, once all of it has arrived. A video's frames are waited for until all are there.
    async fn find(self: &Arc<Self>, id: &str) -> Option<Attached> {
        if !hex(id) {
            return None;
        }
        let dir = self.root.join(id);
        let name = airband_io::files::read_text(&dir.join(".whole")).ok().flatten().filter(|n| !n.is_empty())?;
        let path = Some(dir.join(safe(&name))).filter(|p| p.is_file())?;
        if what(&path) == What::Video {
            self.frames_done(&dir, &path).await;
        }
        // no folder of frames is no frames; one that cannot be read is said (never his file's name), and the file is
        // offered without them
        let mut frames: Vec<PathBuf> = airband_io::files::entries(&dir.join("frames")).unwrap_or_else(|e| {
            if e.kind() != std::io::ErrorKind::NotFound {
                log(format!("the frames beside a video he attached could not be read ({e})"));
            }
            Vec::new()
        });
        frames.sort();
        let bytes = std::fs::metadata(&path).ok()?.len();
        Some(Attached { what: what(&path), bytes, path, frames })
    }

    /// One part of a video he attached, from byte `from`, for the phone to play: a file that is not all here, is
    /// not a video, or was cleared away is gone.
    pub(super) fn video_part(&self, id: &str, from: usize) -> Result<airband_core::radio::PicturePart, airband_core::radio::wire::Refusal> {
        use airband_core::radio::wire::Refusal;
        if !hex(id) {
            return Err(Refusal::Gone);
        }
        let dir = self.root.join(id);
        let name = airband_io::files::read_text(&dir.join(".whole")).ok().flatten().filter(|n| !n.is_empty()).ok_or(Refusal::Gone)?;
        let path = dir.join(safe(&name));
        if what(&path) != What::Video {
            return Err(Refusal::Gone);
        }
        pictures::part_of(&path, from, Say::VideoUnread)
    }

    /// One part of a file an agent sent him ([`Attachments::adopt`]), from byte `from`, for the phone to open: one
    /// that is not all here, or was cleared away, is gone.
    pub(super) fn file_part(&self, id: &str, from: usize) -> Result<airband_core::radio::PicturePart, airband_core::radio::wire::Refusal> {
        use airband_core::radio::wire::Refusal;
        if !hex(id) {
            return Err(Refusal::Gone);
        }
        let dir = self.root.join(id);
        let name = airband_io::files::read_text(&dir.join(".whole")).ok().flatten().filter(|n| !n.is_empty()).ok_or(Refusal::Gone)?;
        pictures::part_of(&dir.join(safe(&name)), from, Say::FileUnread)
    }

    /// A file an agent sent him, kept to show him: a picture as a small copy (as one it looked at is), a video
    /// copied here with its frames pulled out and shown by the first, and any other file copied here under a new
    /// id for his phone to fetch. Copied, so what he is shown is what was sent, whatever the agent does with its
    /// file after. `path` is real and was found fit to send (`sent::fit`). Slow: a copy, a shrink, frames.
    pub(super) async fn adopt(self: &Arc<Self>, path: &Path) -> Result<Adopted, airband_core::agent::NotShared> {
        use airband_core::agent::NotShared;
        let bytes = airband_io::files::metadata(path).map_err(|_| NotShared::Unreadable)?.len();
        if bytes > MOST {
            return Err(NotShared::TooLarge);
        }
        let kind = {
            let path = path.to_path_buf();
            tokio::task::spawn_blocking(move || what(&path)).await.unwrap_or(What::Other)
        };
        if kind == What::Image {
            let p = path.to_path_buf();
            // a picture the image reader cannot open (a format it does not know) is sent as a file
            if let Ok(Some(picture)) = tokio::task::spawn_blocking(move || pictures::keep(&p)).await {
                return Ok(Adopted::Picture(picture));
            }
        }
        let id = config::random_hex(12);
        let dir = self.root.join(&id);
        let name = safe(&path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        let copied = {
            let (from, dir, name) = (path.to_path_buf(), dir.clone(), name.clone());
            tokio::task::spawn_blocking(move || -> std::io::Result<()> {
                airband_io::files::make_folder(&dir)?;
                airband_io::files::copy(&from, &dir.join(&name))?;
                airband_io::files::write_atomic(&dir.join(".whole"), &name)
            })
            .await
        };
        if !matches!(copied, Ok(Ok(()))) {
            airband_io::files::remove_folder(&dir).ok();
            return Err(NotShared::Unreadable);
        }
        let kept = dir.join(&name);
        if kind == What::Video {
            self.frames(&kept);
            self.frames_done(&dir, &kept).await;
            let mut frames = airband_io::files::entries(&dir.join("frames")).unwrap_or_default();
            frames.sort();
            if let Some(first) = frames.first().cloned()
                && let Ok(Some(p)) = tokio::task::spawn_blocking(move || pictures::keep(&first)).await
            {
                return Ok(Adopted::Video(airband_core::radio::Picture { video: Some(airband_core::radio::PictureVideo { id, bytes }), ..p }));
            }
        } else {
            airband_io::files::write_atomic(&dir.join(".ready"), "").ok();
        }
        // any other file, and a video with no frame to show: a chip he opens
        Ok(Adopted::File(airband_core::radio::SentFile { name, bytes, id: Some(id) }))
    }

    /// What an agent is told about the files that came with a message, the pictures to show beside his words in
    /// the chat (an image itself; for a video, its first frame), and each file with no picture by its name and size.
    /// A file that has not all arrived is not left out without a word: his words wait, and he is told.
    pub(super) async fn describe(self: &Arc<Self>, ids: &[String]) -> Result<Described, String> {
        if ids.len() > MOST_AT_ONCE {
            return Err(format!("Send at most {MOST_AT_ONCE} files at once."));
        }
        let (mut lines, mut pictures, mut files) = (Vec::new(), Vec::new(), Vec::new());
        for id in ids {
            let Some(a) = self.find(id).await else {
                return Err(if ids.len() == 1 { "Your file had not arrived. Send it again.".into() } else { "One of your files had not arrived. Send them again.".into() });
            };
            let size = if a.bytes >= 1024 * 1024 { format!("{:.1} MB", a.bytes as f64 / 1_048_576.0) } else { format!("{} KB", a.bytes.div_ceil(1024)) };
            let before = pictures.len();
            match a.what {
                What::Image => {
                    lines.push(format!("- {} (an image, {size})", a.path.display()));
                    pictures.extend(pictures::keep(&a.path));
                }
                What::Video if !a.frames.is_empty() => {
                    lines.push(format!(
                        "- {} (a video, {size}). You cannot watch it, so a frame from each second of it is in {}: {} to {}.",
                        a.path.display(),
                        a.frames[0].parent().map(|p| p.display().to_string()).unwrap_or_default(),
                        a.frames[0].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                        a.frames[a.frames.len() - 1].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
                    ));
                    // the first frame stands for the video in the chat, and says where the video itself is
                    pictures.extend(pictures::keep(&a.frames[0]).map(|p| airband_core::radio::Picture { video: Some(airband_core::radio::PictureVideo { id: id.clone(), bytes: a.bytes }), ..p }));
                }
                What::Video => {
                    lines.push(match airband_core::catalog::frames_programs().iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(" or ") {
                        with if with.is_empty() => format!("- {} (a video, {size}). You cannot watch it: pull frames out of it to look at.", a.path.display()),
                        with => format!("- {} (a video, {size}). You cannot watch it: pull frames out of it to look at, with {with} if it is installed.", a.path.display()),
                    });
                }
                // any other kind: the agent opens it by its path, and his line shows it by name and size
                What::Other => {
                    lines.push(format!("- {} (a file, {size})", a.path.display()));
                    files.push(airband_core::radio::SentFile { id: Some(id.clone()), ..a.sent() });
                }
            }
            // With no preview the file record identifies the original instead.
            if a.what != What::Other && pictures.len() == before {
                files.push(airband_core::radio::SentFile { id: Some(id.clone()), ..a.sent() });
            }
        }
        if lines.is_empty() {
            return Ok(Described { told: String::new(), pictures, files });
        }
        let told = format!("\n\nThe user attached {}, saved on this computer:\n{}", if lines.len() == 1 { "a file" } else { "files" }, lines.join("\n"));
        Ok(Described { told, pictures, files })
    }

}

/// A file an agent sent him, as it is kept to show him ([`Attachments::adopt`]).
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Adopted {
    Picture(airband_core::radio::Picture),
    /// A video, by its first frame.
    Video(airband_core::radio::Picture),
    File(airband_core::radio::SentFile),
}

pub(super) struct Attached {
    pub(super) path: PathBuf,
    pub(super) what: What,
    pub(super) bytes: u64,
    pub(super) frames: Vec<PathBuf>,
}
impl Attached {
    /// The file as his line shows it: by the name it is kept under, which is the one the agent is given.
    fn sent(&self) -> airband_core::radio::SentFile {
        airband_core::radio::SentFile { name: self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), bytes: self.bytes, id: None }
    }
}

/// The files that came with one message, as [`Attachments::describe`] makes them out.
#[derive(Debug, Default)]
pub(super) struct Described {
    /// What the agent is told of them, to go after his words: where each is on this computer, and what it is.
    pub(super) told: String,
    /// The pictures shown beside his words in the chat.
    pub(super) pictures: Vec<airband_core::radio::Picture>,
    /// Each file with no picture, by its name and size, shown in his line as a chip.
    pub(super) files: Vec<airband_core::radio::SentFile>,
}

/// The most files one message can carry: far more than he would send, so that a count is never why his words
/// did not go. Each is still held to its own size.
const MOST_AT_ONCE: usize = 100;

/// Old attachments are cleared when the tower starts.
pub(super) fn prune() {
    airband_io::files::prune_older(&root(), ATTACHMENTS_KEPT_FOR);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Attachments kept in `root`, their frames pulled out by this computer's own programs.
    fn at(root: &Path) -> Arc<Attachments> {
        Attachments::at(root.to_path_buf(), Arc::new(edges::procs::SystemProcs))
    }

    #[tokio::test]
    async fn a_file_that_has_not_arrived_holds_his_words_back_and_says_so() {
        let kept = at(&root());
        assert!(kept.describe(&[]).await.unwrap().told.is_empty(), "no files, nothing to say");
        assert!(kept.describe(&["not-one-of-ours".into()]).await.is_err());
        assert!(kept.describe(&vec!["x".to_string(); MOST_AT_ONCE + 1]).await.is_err(), "more than one message carries");
    }

    /// A video he attached is there for the phone to play, in parts, once all of it has come; any other file,
    /// one still arriving, and an id that is not one are gone.
    #[test]
    fn a_whole_video_is_served_in_parts_and_nothing_else_is() {
        use airband_core::radio::{PICTURE_PART, wire::Refusal};
        let root = std::env::temp_dir().join(format!("airband-video-{}", crate::config::random_hex(4)));
        let kept = at(&root);
        let mut video = b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom".to_vec();
        video.resize(PICTURE_PART + 10, 7);
        // kept as `take` leaves a file: in its folder under its id, with the name it is whole under
        let put = |id: &str, name: &str, bytes: &[u8], whole: bool| {
            std::fs::create_dir_all(root.join(id)).unwrap();
            std::fs::write(root.join(id).join(name), bytes).unwrap();
            if whole {
                std::fs::write(root.join(id).join(".whole"), name).unwrap();
            }
        };
        let (id, arriving, other) = ("ef".repeat(12), "34".repeat(12), "12".repeat(12));
        put(&id, "clip.mp4", &video, true);
        put(&arriving, "clip.mp4", &video[..100], false);
        put(&other, "note.txt", b"just words", true);
        let first = kept.video_part(&id, 0).unwrap();
        assert_eq!((first.next as usize, first.done, first.total), (PICTURE_PART, false, Some(video.len() as u64)), "each part says how long the whole is");
        let last = kept.video_part(&id, first.next as usize).unwrap();
        assert!(last.done);
        let got: Vec<u8> = [first.data, last.data].iter().flat_map(|d| airband_core::encode::unbase64(d).unwrap()).collect();
        assert_eq!(got, video);
        assert_eq!(kept.video_part(&arriving, 0).unwrap_err(), Refusal::Gone, "a video still arriving is not offered");
        assert_eq!(kept.video_part(&other, 0).unwrap_err(), Refusal::Gone, "a file that is not a video is not served as one");
        assert_eq!(kept.video_part("../etc", 0).unwrap_err(), Refusal::Gone);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A file that is no picture (a PDF) keeps its name, made safe; the agent is told it is a file, where it is and
    /// how large, and never that it is an image or a photo; his line has it by that name and size.
    #[tokio::test]
    async fn a_file_of_any_kind_keeps_its_safe_name_and_is_called_a_file() {
        let root = std::env::temp_dir().join(format!("airband-anyfile-{}", config::random_hex(4)));
        let kept = at(&root);
        let id = "be".repeat(8);
        let bytes = b"%PDF-1.7\n1 0 obj << >> endobj\n%%EOF\n";
        let part = AttachmentPart { id: id.clone(), name: "Q3 report (final).pdf".into(), from: 0, total: bytes.len() as u64, data: airband_core::encode::base64(bytes) };
        assert_eq!(kept.take(part), Ok(bytes.len() as u64));
        let described = kept.describe(std::slice::from_ref(&id)).await.unwrap();
        let path = root.join(&id).join("Q3-report--final-.pdf");
        assert_eq!(std::fs::read(&path).unwrap(), bytes, "kept whole under its safe name");
        assert_eq!(described.told, format!("\n\nThe user attached a file, saved on this computer:\n- {} (a file, 1 KB)", path.display()));
        assert!(described.pictures.is_empty(), "a file with no picture shows none");
        assert_eq!(described.files, [airband_core::radio::SentFile { name: "Q3-report--final-.pdf".into(), bytes: bytes.len() as u64, id: Some(id.clone()) }]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_part_sent_again_after_the_file_is_whole_finds_it_whole() {
        let root = std::env::temp_dir().join(format!("airband-again-{}", crate::config::random_hex(4)));
        let id = "ab".repeat(16);
        let part = |from: u64, data: &[u8]| AttachmentPart { id: id.clone(), name: "note.txt".into(), from, total: 6, data: airband_core::encode::base64(data) };
        assert_eq!(at(&root).take(part(0, b"abc")).unwrap(), 3);
        assert_eq!(at(&root).take(part(3, b"def")).unwrap(), 6);
        // its answer was lost, and the radio sends the first part again
        assert_eq!(at(&root).take(part(0, b"abc")).unwrap(), 6);
        assert!(!root.join(&id).join(".got").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A video whose frames are still being made is offered only once its program has ended, with every frame,
    /// and nothing of his file's name is written in the log on the way.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_videos_frames_are_waited_for_until_their_program_has_ended() {
        let root = std::env::temp_dir().join(format!("airband-frames-{}", config::random_hex(4)));
        let id = "cd".repeat(8);
        let dir = root.join(&id);
        std::fs::create_dir_all(dir.join("frames")).unwrap();
        std::fs::write(dir.join("secret-holiday.mp4"), b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom").unwrap();
        std::fs::write(dir.join(".whole"), "secret-holiday.mp4").unwrap();
        // its program is still running: one frame written so far
        let kept = at(&root);
        let (done, waiting) = tokio::sync::watch::channel(false);
        crate::lock::held(&kept.making).push((dir.clone(), waiting));
        std::fs::write(dir.join("frames").join("f001.jpg"), b"x").unwrap();
        let (finding, found_id) = (kept.clone(), id.clone());
        let found = tokio::spawn(async move { finding.find(&found_id).await });
        // until it waits on the program
        while done.receiver_count() < 2 {
            tokio::task::yield_now().await;
        }
        assert!(!found.is_finished(), "offered while its frames were still being made");
        std::fs::write(dir.join("frames").join("f002.jpg"), b"x").unwrap();
        std::fs::write(dir.join(".ready"), "").unwrap();
        crate::lock::held(&kept.making).retain(|(d, _)| *d != dir);
        done.send(true).ok();
        let a = found.await.unwrap().unwrap();
        assert_eq!(a.frames.len(), 2, "every frame, never part of them");
        assert!(!crate::tower::logged::take().iter().any(|l| l.contains("secret-holiday")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn a_file_not_yet_whole_is_not_found_and_nothing_is_waited_for() {
        let root = std::env::temp_dir().join(format!("airband-notyet-{}", config::random_hex(4)));
        let part = AttachmentPart { id: "ef".repeat(8), name: "a.txt".into(), from: 0, total: 6, data: airband_core::encode::base64(b"abc") };
        assert_eq!(at(&root).take(part), Ok(3));
        assert!(at(&root).find(&"ef".repeat(8)).await.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_name_cannot_leave_its_folder() {
        assert_eq!(safe("../../etc/passwd"), "passwd");
        assert_eq!(safe("IMG 0042 (1).HEIC"), "IMG-0042--1-.HEIC");
        assert_eq!(safe("..\\..\\x.mov"), "x.mov");
        assert_eq!(safe("...."), "file");
        assert_eq!(safe(""), "file");
        assert!(hex("a1b2c3d4e5f6") && !hex("../x") && !hex("abc"));
        // a file is what its bytes say, whatever it is called
        let dir = std::env::temp_dir().join(format!("airband-what-{}", config::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let png = file("a.txt", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR");
        let mp4 = file("b.png", b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom");
        let text = file("c.jpg", b"only words");
        assert_eq!((what(&png), what(&mp4), what(&text)), (What::Image, What::Video, What::Other));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_parts_of_one_file_go_into_one_file_whatever_names_they_carry() {
        let root = std::env::temp_dir().join(format!("airband-parts-{}", config::random_hex(4)));
        let part = |name: &str, from: u64, data: &[u8]| AttachmentPart { id: "a1b2c3d4e5f6".into(), name: name.into(), from, total: 6, data: airband_core::encode::base64(data) };
        assert_eq!(at(&root).take(part("photo.png", 0, b"abc")), Ok(3));
        // the second part says another name: it is still the same file, and the file is now whole
        assert_eq!(at(&root).take(part("other.png", 3, b"def")), Ok(6));
        let dir = root.join("a1b2c3d4e5f6");
        assert_eq!(std::fs::read(dir.join("photo.png")).unwrap(), b"abcdef");
        assert!(!dir.join("other.png").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_part_said_to_start_past_any_end_is_refused_never_wrapped_round() {
        let root = std::env::temp_dir().join(format!("airband-parts-{}", config::random_hex(4)));
        let part = AttachmentPart { id: "a1b2c3d4e5f7".into(), name: "x.png".into(), from: u64::MAX - 1, total: 6, data: airband_core::encode::base64(b"abc") };
        assert_eq!(at(&root).take(part), Err("a part runs past the end of the file".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }
}
