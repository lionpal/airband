//! Pictures an agent looked at or made for him. The tower keeps a copy of each (a JPEG, 4096 pixels at most on
//! its long side) in `~/.airband/pictures`, named by what the original was, so the same file seen twice is kept
//! once. A copy goes to the phone only when it asks, in parts.
use super::*;
use airband_core::radio::{PICTURE_PART, Picture, PicturePart, wire::Refusal};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use sha2::{Digest, Sha256};
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// The longest side of a kept copy, in pixels: sharp on a phone held close and zoomed, and as large as a photo he
/// attaches is made.
const LONG_SIDE: u32 = 4096;
/// An original larger than this is not read: it is not a screenshot or a chart.
const TOO_LARGE: u64 = 40 * 1024 * 1024;
/// A JPEG no larger than [`LONG_SIDE`], already upright, and no more bytes than this is kept as it came: made
/// again it would only lose detail. One saved at a quality far above what a phone shows is made again.
const KEPT_AS_IT_CAME: usize = 12 * 1024 * 1024;
/// How many pictures one message carries.
pub(super) const PER_MESSAGE: usize = 4;
/// The JPEG quality a copy is made at.
const QUALITY: u8 = 90;
/// Said in each copy's id, so a picture first kept by a tower that made smaller copies is made again, and never
/// found as the small one a phone already has under the old id.
const MADE_AS: &str = "4096/90";
/// Distinct version tag for GIF inputs so previously flattened static copies re-keep as animated GIFs.
const MADE_AS_GIF: &str = "4096/90/gif";

/// A picture an agent touched since it last spoke.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Seen {
    pub(super) picture: Picture,
    /// The agent meant him to see it.
    pub(super) shown: bool,
}

fn folder() -> PathBuf {
    config::dir().join("pictures")
}

/// Where the copy with this id is. Nothing for an id that is not one of ours, so a request cannot name another file.
fn file(id: &str) -> Option<PathBuf> {
    airband_core::encode::is_hex(id, 24..=24).then(|| folder().join(format!("{id}.jpg")))
}

/// Keep a copy of the picture at `path`. Nothing if it is not there, not a picture, or too large. Slow (it
/// decodes and shrinks the picture): not for a thread that others wait on.
pub(super) fn keep(path: &Path) -> Option<Picture> {
    keep_as(copy_id(path)?, || airband_io::files::read_bytes(path).ok().flatten())
}

/// The id saved in the chat for this original, without decoding the picture again.
pub(super) fn copy_id(path: &Path) -> Option<String> {
    let meta = airband_io::files::metadata(path).ok().filter(|m| m.is_file() && m.len() <= TOO_LARGE)?;
    let modified = crate::adapters::written(path)?;
    let made = if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("gif")) { MADE_AS_GIF } else { MADE_AS };
    let digest = Sha256::digest(format!("{made}\n{}\n{}\n{modified}", path.display(), meta.len()));
    Some(airband_core::encode::hex(&digest[..12]))
}

/// The pictures he pasted in with each thing he typed at an agent's keyboard, kept: one list per thing typed,
/// empty for what was not his.
pub(super) fn pasted(told: &[crate::adapters::Told]) -> Vec<Vec<airband_core::radio::Picture>> {
    told.iter().map(|t| if t.his { t.images.iter().filter_map(|bytes| keep_bytes(bytes)).collect() } else { Vec::new() }).collect()
}

fn keep_bytes(bytes: &[u8]) -> Option<Picture> {
    if bytes.len() as u64 > TOO_LARGE {
        return None;
    }
    let made = if bytes.starts_with(b"GIF8") { MADE_AS_GIF } else { MADE_AS };
    let mut digest = Sha256::new();
    digest.update(made);
    digest.update(bytes);
    keep_as(airband_core::encode::hex(&digest.finalize()[..12]), || Some(bytes.to_vec()))
}

/// The copy kept under `id`: the one already there, or one made now from the picture `read` gives.
fn keep_as(id: String, read: impl FnOnce() -> Option<Vec<u8>>) -> Option<Picture> {
    let out = file(&id)?;
    // seen before: read its size from the copy's header, sniffing bytes so animated GIFs cached under `.jpg` read cleanly
    if let Ok(kept) = airband_io::files::metadata(&out) {
        let (width, height) = ImageReader::open(&out).ok()?.with_guessed_format().ok()?.into_dimensions().ok()?;
        return Some(Picture { id, width, height, bytes: kept.len() as u32, video: None });
    }
    let original = read()?;
    let (bytes, width, height) = copy_of(&original)?;
    airband_io::files::write_atomic(&out, &bytes).ok()?;
    Some(Picture { id, width, height, bytes: bytes.len() as u32, video: None })
}

/// Whether `original` is a valid GIF containing more than one frame.
fn is_animated_gif(original: &[u8]) -> bool {
    use image::AnimationDecoder;
    let Ok(decoder) = image::codecs::gif::GifDecoder::new(Cursor::new(original)) else { return false };
    let mut frames = decoder.into_frames();
    matches!((frames.next(), frames.next()), (Some(Ok(_)), Some(Ok(_))))
}

/// The copy of a picture, as JPEG (or as-is for an animated GIF within size limits), and how wide and tall it
/// shows. A JPEG already small enough and upright is kept byte for byte; an animated GIF within the same limits
/// is also kept byte for byte so clients can play its frames. Anything else (larger, rotated, or static PNG, GIF,
/// WebP) is turned upright and made no larger than [`LONG_SIDE`], encoded as JPEG.
fn copy_of(original: &[u8]) -> Option<(std::borrow::Cow<'_, [u8]>, u32, u32)> {
    let reader = ImageReader::new(Cursor::new(original)).with_guessed_format().ok()?;
    let format = reader.format();
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    if format == Some(ImageFormat::Jpeg) && width.max(height) <= LONG_SIDE && orientation == Orientation::NoTransforms && original.len() <= KEPT_AS_IT_CAME {
        return Some((original.into(), width, height));
    }
    if format == Some(ImageFormat::Gif) && width.max(height) <= LONG_SIDE && original.len() <= KEPT_AS_IT_CAME && is_animated_gif(original) {
        return Some((original.into(), width, height));
    }
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    img.apply_orientation(orientation);
    let img = if img.width().max(img.height()) > LONG_SIDE { img.resize(LONG_SIDE, LONG_SIDE, image::imageops::FilterType::CatmullRom) } else { img };
    let rgb = img.to_rgb8();
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, QUALITY).encode_image(&rgb).ok()?;
    Some((bytes.into(), rgb.width(), rgb.height()))
}

/// The picture files an agent put in what it wrote: Markdown images (`![chart](out/chart.png)`) and Markdown
/// links to image files (`[shot.png](file:///.../shot.png)`), as the Markdown parser finds them, in order, each
/// by its real path. A path that is only mentioned in plain text is words, and stays words. What an agent writes
/// is not trusted to name any file on his computer: one outside its own folder, the system's temporary folders,
/// and an agent's own scratch/artifact folder is not opened, and the log says so.
pub(super) fn in_markdown(text: &str, cwd: Option<&str>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for named in airband_core::prose::linked_images(text) {
        let Some(path) = local_path(&named) else { continue };
        match named_file(&path, cwd.map(Path::new)) {
            Ok(path) if !out.contains(&path) => out.push(path),
            Ok(_) | Err(NotOpened::NoFile) => {}
            Err(NotOpened::Outside) => log(format!("pictures: an agent wrote {named} as a picture; it is outside its folder and the temporary folders, and is not opened")),
        }
    }
    out
}

/// Resolve a Markdown link or image destination to a local path. Decodes `file://` URIs (ignoring any
/// `?query` or `#fragment`), skips web URLs, and leaves plain paths as written.
pub(super) fn local_path(dest: &str) -> Option<PathBuf> {
    if dest.len() >= 7 && dest[..7].eq_ignore_ascii_case("file://") {
        let normalized = format!("file://{}", &dest[7..]);
        let bare = normalized.split(['#', '?']).next().unwrap_or(&normalized);
        return crate::adapters::file_path(bare).map(PathBuf::from);
    }
    if (dest.len() >= 7 && dest[..7].eq_ignore_ascii_case("http://"))
        || (dest.len() >= 8 && dest[..8].eq_ignore_ascii_case("https://"))
    {
        return None;
    }
    Some(PathBuf::from(dest))
}

/// Why a picture an agent named in what it wrote is not opened.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum NotOpened {
    /// No file is there: a picture on the web, one that is not there, or one from the agent's folder when its
    /// folder is not known.
    NoFile,
    /// The file is outside the agent's own folder, the system's temporary folders, and agent scratch folders.
    Outside,
}

/// The file a picture an agent named is, by its real path (links and `..` followed): a path from its own
/// folder needs that folder, and only a file inside that folder, a temporary folder, or an agent scratch folder
/// (outside dot-prefixed internal subfolders) is one.
fn named_file(named: &Path, cwd: Option<&Path>) -> Result<PathBuf, NotOpened> {
    let path = match cwd {
        _ if named.is_absolute() => named.to_path_buf(),
        Some(cwd) => cwd.join(named),
        None => return Err(NotOpened::NoFile),
    };
    let real = airband_io::files::real_path(&path).ok().filter(|p| p.is_file()).ok_or(NotOpened::NoFile)?;
    let home = config::home();
    let home_real = airband_io::files::real_path(&home).ok();
    let in_cwd = cwd.and_then(|folder| airband_io::files::real_path(folder).ok()).is_some_and(|folder| real.starts_with(folder));
    let in_temp = temporary_folders().into_iter().filter_map(|folder| airband_io::files::real_path(&folder).ok()).any(|folder| {
        real.starts_with(&folder) && !home_real.as_ref().is_some_and(|h| h.starts_with(&folder) && real.starts_with(h))
    });
    let inside = in_cwd || in_temp || in_agent_scratch(&real, &agent_scratch_folders(&home));
    if inside { Ok(real) } else { Err(NotOpened::Outside) }
}

/// The system's temporary folders, where an agent writes what it makes for the moment: this user's own, and on
/// Unix the shared one.
pub(super) fn temporary_folders() -> Vec<PathBuf> {
    let mut folders = vec![std::env::temp_dir()];
    if cfg!(unix) {
        folders.push(PathBuf::from("/tmp"));
    }
    folders
}

/// Folders inside a tool's own data directory where agents save artifacts and scratch files for the user
/// (such as Antigravity CLI's `brain/`).
pub(super) fn agent_scratch_folders(home: &Path) -> Vec<PathBuf> {
    vec![crate::adapters::tools::antigravity_cli::brain_under(home)]
}

/// Whether `real` sits inside one of `folders` without passing through any dot-prefixed subfolder or dotfile
/// beneath that root (so internal folders like `.system_generated` stay out of bounds).
pub(super) fn in_agent_scratch(real: &Path, folders: &[PathBuf]) -> bool {
    folders.iter().filter_map(|folder| airband_io::files::real_path(folder).ok()).any(|folder| {
        real.strip_prefix(&folder).ok().is_some_and(|rel| {
            rel.components().next().is_some()
                && rel.components().all(|c| !c.as_os_str().to_string_lossy().starts_with('.'))
        })
    })
}

/// The pictures that go with what an agent just said: the ones it sent him by name (`sent`, every one of them),
/// then the ones its tool showed him, then the ones it named, [`PER_MESSAGE`] at most of those.
pub(super) fn for_message(seen: Vec<Seen>, sent: Vec<Picture>, named: Vec<Picture>) -> Vec<Picture> {
    let mut out: Vec<Picture> = Vec::new();
    let most = PER_MESSAGE.max(sent.len());
    // What it sent him, and what it names in what it says. A picture it only looked at while working is not his
    // to be shown: most of those are his own screenshots coming back, or scraps it made for itself.
    let shown = seen.iter().filter(|s| s.shown).map(|s| s.picture.clone());
    for p in sent.into_iter().chain(shown).chain(named) {
        if out.len() < most && !out.iter().any(|o| o.id == p.id) {
            out.push(p);
        }
    }
    out
}

/// One part of a kept copy, from byte `from`. A copy that is not there (never kept, or pruned) is gone; one that
/// is there and cannot be read is trouble on this computer, said as such: the phone may ask again.
pub(super) fn part(id: &str, from: usize) -> Result<PicturePart, Refusal> {
    part_of(&file(id).ok_or(Refusal::Gone)?, from, Say::PictureUnread)
}

/// One part of the file at `path`, from byte `from`, as a picture's parts go. A file that is not there is gone;
/// one that is there and cannot be read is said to him as `unread`.
pub(super) fn part_of(path: &Path, from: usize, unread: Say<'static>) -> Result<PicturePart, Refusal> {
    // what the system said is for this computer's log; he is told the file could not be read
    let trouble = |e: std::io::Error| {
        log(format!("a kept file could not be read ({:?})", e.kind()));
        Refusal::NotNow { reason: unread.said() }
    };
    let gone_or = |e: std::io::Error| if e.kind() == std::io::ErrorKind::NotFound { Refusal::Gone } else { trouble(e) };
    let len = airband_io::files::metadata(path).map_err(gone_or)?.len() as usize;
    if from > len {
        return Err(Refusal::BadAsk { reason: format!("the file is {len} bytes long, and the part asked for starts at {from}") });
    }
    let buf = airband_io::files::read_part(path, from as u64, PICTURE_PART.min(len - from) as u64).map_err(gone_or)?;
    let next = from + buf.len();
    Ok(PicturePart { data: airband_core::encode::base64(&buf), next: next as u32, done: next >= len, total: Some(len as u64) })
}

/// Drop copies nobody will ask for again.
pub(super) fn prune() {
    airband_io::files::prune_older(&folder(), super::KEPT_FOR);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_that_cannot_be_read_is_said_without_the_systems_words() {
        let home = std::env::temp_dir().join(format!("airband-picture-unread-{}", crate::config::random_hex(4)));
        crate::config::tests_home::set(home.clone());
        let id = "ab".repeat(12);
        // something is there under its name, and it cannot be read as a file
        std::fs::create_dir_all(file(&id).unwrap()).unwrap();
        assert_eq!(part(&id, 0).unwrap_err(), Refusal::NotNow { reason: "airband could not read that picture.".into() });
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_copy_that_is_not_there_is_gone_and_an_id_not_ours_names_no_file() {
        assert_eq!(part("not-an-id", 0).unwrap_err(), Refusal::Gone);
        assert_eq!(part(&"0".repeat(24), 0).unwrap_err(), Refusal::Gone, "never kept, or pruned");
    }

    fn pic(id: &str) -> Picture {
        Picture { id: id.into(), width: 1, height: 1, bytes: 1, video: None }
    }
    #[test]
    fn shown_then_named_and_nothing_it_only_looked_at() {
        let seen = vec![Seen { picture: pic("a"), shown: false }, Seen { picture: pic("b"), shown: true }, Seen { picture: pic("c"), shown: false }, Seen { picture: pic("d"), shown: false }];
        let ids: Vec<String> = for_message(seen.clone(), Vec::new(), vec![pic("n"), pic("b")]).into_iter().map(|p| p.id).collect();
        assert_eq!(ids, ["b", "n"]);
        // what it sent by name goes first, every one of it, before what its tool showed
        let sent: Vec<Picture> = (0..PER_MESSAGE + 1).map(|i| pic(&format!("s{i}"))).collect();
        let ids: Vec<String> = for_message(seen, sent, vec![pic("n")]).into_iter().map(|p| p.id).collect();
        assert_eq!(ids, ["s0", "s1", "s2", "s3", "s4"]);
    }
    #[test]
    fn a_picture_written_as_a_markdown_image_is_found_and_one_only_mentioned_is_not() {
        let dir = std::env::temp_dir().join(format!("airband-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("chart.png"), b"x").unwrap();
        let abs = dir.join("chart.png").display().to_string();
        let cwd = dir.display().to_string();
        let real = airband_io::files::real_path(&dir.join("chart.png")).unwrap();
        assert_eq!(in_markdown("Here it is: ![the chart](chart.png)", Some(&cwd)), vec![real.clone()]);
        assert_eq!(in_markdown(&format!("![]({abs}) and again ![]({abs})"), Some(&cwd)), vec![real.clone()]);
        // words that name a file, a file that is not there, and a picture on the web
        assert!(in_markdown(&format!("See `chart.png`, also ({abs}). ![gone](missing.png) ![web](https://example.com/a.png)"), Some(&cwd)).is_empty());
        // with no folder known for the agent, a path from its folder is not looked for anywhere else; a whole one is
        assert!(in_markdown("![the chart](chart.png)", None).is_empty());
        assert_eq!(in_markdown(&format!("![]({abs})"), None), vec![real.clone()]);
        // a Markdown link to an image file (including file:/// URIs with percent-encoding or a fragment) is found,
        // while links to non-images stay words
        let spaced = dir.join("my shot.png");
        std::fs::write(&spaced, b"x").unwrap();
        let spaced_real = airband_io::files::real_path(&spaced).unwrap();
        let uri = format!("file:///{}", spaced.to_string_lossy().replace('\\', "/").trim_start_matches('/').replace(' ', "%20"));
        assert_eq!(in_markdown(&format!("See [my shot.png]({uri}#top) and [notes.md](file:///x/notes.md)"), Some(&cwd)), vec![spaced_real]);
        assert_eq!(in_markdown("[chart](chart.png)", Some(&cwd)), vec![real]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn linked_images_in_an_agents_brain_folder_are_found_while_internal_and_sibling_files_stay_blocked() {
        let home = home("brain");
        let project = home.join("code").join("shop");
        let brain = crate::adapters::tools::antigravity_cli::brain_under(&home);
        let scratch = brain.join("conv-1").join("scratch");
        let internal = brain.join("conv-1").join(".system_generated");
        let sibling = brain.parent().unwrap().to_path_buf();
        for dir in [&project, &scratch, &internal] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let shot = scratch.join("screen.png");
        let hidden = internal.join("hidden.png");
        let outside = sibling.join("token.png");
        for f in [&shot, &hidden, &outside] {
            std::fs::write(f, b"x").unwrap();
        }
        let uri = |p: &Path| format!("file:///{}", p.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
        let cwd = project.display().to_string();
        assert_eq!(
            in_markdown(&format!("1. [screen.png]({})
2. [hidden.png]({})
3. [token.png]({})", uri(&shot), uri(&hidden), uri(&outside)), Some(&cwd)),
            vec![airband_io::files::real_path(&shot).unwrap()],
        );
        assert_eq!(named_file(&hidden, Some(&project)), Err(NotOpened::Outside));
        assert_eq!(named_file(&outside, Some(&project)), Err(NotOpened::Outside));
        let _ = std::fs::remove_dir_all(&home);
    }
    #[test]
    fn a_picture_an_agent_names_outside_its_folder_and_the_temporary_folders_is_not_opened() {
        // the crate's own folder stands for an agent's, outside the temporary folders
        let cwd = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(named_file(Path::new("Cargo.toml"), Some(cwd)), Ok(airband_io::files::real_path(&cwd.join("Cargo.toml")).unwrap()));
        assert_eq!(named_file(Path::new("../../Cargo.toml"), Some(cwd)), Err(NotOpened::Outside), "out of its folder by ..");
        let elsewhere = cwd.join("Cargo.toml");
        let dir = std::env::temp_dir().join(format!("airband-pictures-out-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(named_file(&elsewhere, Some(&dir)), Err(NotOpened::Outside), "a whole path to another folder");
        assert_eq!(named_file(&elsewhere, None), Err(NotOpened::Outside));
        assert_eq!(named_file(Path::new("missing.png"), Some(&dir)), Err(NotOpened::NoFile));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&elsewhere, dir.join("link.png")).unwrap();
            assert_eq!(named_file(Path::new("link.png"), Some(&dir)), Err(NotOpened::Outside), "a link out of a temporary folder");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// A picture `width` by `height`, red on its left half and blue on its right.
    fn halves(width: u32, height: u32) -> image::RgbImage {
        image::RgbImage::from_fn(width, height, |x, _| if x < width / 2 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) })
    }
    fn encoded(image: &image::RgbImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, format).unwrap();
        out.into_inner()
    }
    fn jpeg(image: &image::RgbImage, quality: u8) -> Vec<u8> {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(image).unwrap();
        out
    }
    /// The same JPEG, saying the camera was held turned (EXIF orientation 6: to be turned a quarter clockwise).
    fn turned(plain: &[u8]) -> Vec<u8> {
        let mut exif = b"Exif  II*     ".to_vec();
        exif.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
        let mut out = plain[..2].to_vec();
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&exif);
        out.extend_from_slice(&plain[2..]);
        out
    }
    /// A home of the test's own, so what is kept goes nowhere real.
    fn home(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("airband-pictures-{name}-{}", crate::config::random_hex(4)));
        crate::config::tests_home::set(home.clone());
        home
    }
    fn kept(p: &Picture) -> Vec<u8> {
        airband_io::files::read_bytes(&file(&p.id).unwrap()).unwrap().unwrap()
    }
    fn format_of(bytes: &[u8]) -> Option<ImageFormat> {
        ImageReader::new(Cursor::new(bytes)).with_guessed_format().unwrap().format()
    }

    #[test]
    fn a_picture_larger_than_the_long_side_is_made_that_size_smoothly_at_the_quality() {
        let home = home("large");
        let original = halves(LONG_SIDE * 2, 600);
        let p = keep_bytes(&encoded(&original, ImageFormat::Png)).unwrap();
        assert_eq!((p.width, p.height), (LONG_SIDE, 300));
        let copy = kept(&p);
        assert_eq!(p.bytes as usize, copy.len());
        let made = DynamicImage::ImageRgb8(original).resize_exact(LONG_SIDE, 300, image::imageops::FilterType::CatmullRom).to_rgb8();
        assert_eq!(copy, jpeg(&made, QUALITY), "made with CatmullRom at the quality, and nothing else");
        // a large JPEG is made smaller too, on whichever side is long
        let p = keep_bytes(&jpeg(&halves(500, LONG_SIDE + 1000), 95)).unwrap();
        assert_eq!((p.width, p.height), (402, LONG_SIDE));
        assert_eq!(image::load_from_memory(&kept(&p)).unwrap().height(), LONG_SIDE);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_jpeg_already_small_enough_and_upright_is_kept_byte_for_byte() {
        let home = home("as-it-came");
        for (width, height) in [(1200, 800), (LONG_SIDE, 3072)] {
            let original = jpeg(&halves(width, height), 70);
            let p = keep_bytes(&original).unwrap();
            assert_eq!((p.width, p.height, p.bytes as usize), (width, height, original.len()));
            assert_eq!(kept(&p), original, "{width} by {height} is kept as it came");
        }
        // from a file as from bytes: and seen again, the same copy
        let dir = home.join("agent");
        std::fs::create_dir_all(&dir).unwrap();
        let original = jpeg(&halves(640, 480), 80);
        std::fs::write(dir.join("shot.jpg"), &original).unwrap();
        let p = keep(&dir.join("shot.jpg")).unwrap();
        assert_eq!(kept(&p), original);
        assert_eq!(keep(&dir.join("shot.jpg")).unwrap(), p);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_jpeg_the_camera_says_was_held_turned_is_kept_upright() {
        let home = home("turned");
        // wide as stored, red on the left: held upright, so its copy is tall, red at the top
        let original = turned(&jpeg(&halves(400, 200), 90));
        let p = keep_bytes(&original).unwrap();
        assert_eq!((p.width, p.height), (200, 400), "the size it shows, which the apps lay it out by");
        let copy = kept(&p);
        assert_ne!(copy, original, "made again, upright, and saying nothing of how it was held");
        let mut decoder = ImageReader::new(Cursor::new(&copy)).with_guessed_format().unwrap().into_decoder().unwrap();
        assert_eq!(decoder.orientation().unwrap(), Orientation::NoTransforms);
        let shown = DynamicImage::from_decoder(decoder).unwrap().to_rgb8();
        assert_eq!(shown.dimensions(), (200, 400));
        assert!(shown.get_pixel(100, 20).0[0] > 200 && shown.get_pixel(100, 380).0[2] > 200, "red at the top, blue at the bottom");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_png_or_gif_or_webp_is_kept_as_a_jpeg_and_what_is_not_read_here_is_no_picture() {
        let home = home("kinds");
        let image = halves(300, 200);
        for format in [ImageFormat::Png, ImageFormat::Gif, ImageFormat::WebP] {
            let p = keep_bytes(&encoded(&image, format)).unwrap_or_else(|| panic!("{format:?} was not kept"));
            assert_eq!((p.width, p.height), (300, 200), "{format:?}");
            assert_eq!(format_of(&kept(&p)), Some(ImageFormat::Jpeg), "{format:?}");
        }
        // a HEIC is not read on this computer (the phone sends its photos as JPEG), nor is what is no picture
        assert!(keep_bytes(b"   ftypheic    mif1heic and the rest of a HEIC").is_none());
        assert!(keep_bytes(b"not a picture").is_none());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn an_animated_gif_is_kept_as_gif_byte_for_byte_and_reused_from_cache() {
        let home = home("animated-gif");
        let mut gif = Vec::new();
        {
            let mut enc = image::codecs::gif::GifEncoder::new(&mut gif);
            let f1 = image::Frame::new(image::RgbaImage::from_pixel(40, 24, image::Rgba([255, 0, 0, 255])));
            let f2 = image::Frame::new(image::RgbaImage::from_pixel(40, 24, image::Rgba([0, 0, 255, 255])));
            enc.encode_frames([f1, f2]).unwrap();
        }
        let p = keep_bytes(&gif).expect("animated gif was kept");
        assert_eq!((p.width, p.height, p.bytes as usize), (40, 24, gif.len()));
        let copy = kept(&p);
        assert_eq!(copy, gif);
        assert_eq!(format_of(&copy), Some(ImageFormat::Gif));
        assert!(is_animated_gif(&copy));
        // Second call hits the cached file and reads dimensions by magic bytes even though the cache filename ends in .jpg.
        let p2 = keep_bytes(&gif).expect("cached animated gif was reused");
        assert_eq!(p2, p);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn only_our_own_ids_name_a_file() {
        assert!(file("../../etc/passwd").is_none() && file("0123456789abcdef01234567").is_some());
    }
}
