//! Files that go with a message between agents, and with its answer (`airband_core::peer::files`).
//!
//! The asking side: the files an agent names are looked at by the one rule for what an agent may send him
//! (`sent::look`), each copied into a folder of the tower's own under a new id, its bytes counted and hashed as
//! they are copied, and offered to the pair the message goes over. The message names them; the other side asks
//! for each in parts on the pair's sealed channel, as his phone fetches a file an agent sent him, and is given
//! only what was offered to it. A secret transfer (one that names a file from where his secrets live, or that the
//! agent marks secret) has every file copied where only he can read it and held: nothing of it is given until he
//! allows that one transfer on his phone (`hold`), and the approval is used once, for those bytes, to that agent.
//!
//! The receiving side keeps each file in a folder of the task's own (`~/.airband/inbox/<task>`), checks it is all
//! there and is the bytes named, and tells the agent each one's path. A secret one is made readable only by its
//! owner before a byte of it is written, and nothing of what it holds is put into any message or line.
//!
//! The log has counts and sizes, and each file as a hash of its name (salted afresh each time the tower starts, so
//! a name cannot be looked up from it): never a file's name or where it is.
use super::*;
use airband_core::agent::{NotShared, SHARE_MOST, ShareOutcome};
use airband_core::peer::files::{AnswerFiles, AnswerTaken, Attached, Destination, FILE_MOST, FILES, FileKind, FilePartAsk, PeerFile, PeerTransfer, SecretFile, SecretSend, TRANSFER_MOST};
use airband_core::radio::wire::{Endpoint, Refusal};
use airband_core::radio::{PeerEnd, PeerParty, PicturePart, Picture};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The most one file may be.
const MOST: u64 = FILE_MOST;
/// How much of a file is read at once while it is copied.
const READ_AT_ONCE: u64 = 1024 * 1024;
/// A copy offered to another computer is cleared after this, whether or not it was asked for.
const OFFERED_FOR: Duration = Duration::from_secs(86_400);
/// What came to an agent here is kept as long as what he attaches.
const INBOX_KEPT_FOR: Duration = Duration::from_secs(14 * 86_400);

fn outgoing() -> PathBuf {
    config::dir().join("outgoing")
}
fn inbox() -> PathBuf {
    config::dir().join("inbox")
}

/// Old copies and old inboxes are cleared when the tower starts.
pub(in crate::tower) fn prune() {
    airband_io::files::prune_older(&outgoing(), OFFERED_FOR);
    airband_io::files::prune_older(&inbox(), INBOX_KEPT_FOR);
}

/// A file this computer offered: to which pair, the copy, whether it is a secret one, and whether it is held
/// until he allows it.
pub(in crate::tower) struct Offered {
    pair: String,
    path: PathBuf,
    secret: bool,
    held: bool,
    check: Option<(u64, String)>,
}

/// A file an agent named, found fit to go: as it named it, its real path, whether it goes in a secret transfer,
/// and whether it is itself from where his secrets live.
pub(super) struct Named {
    as_named: String,
    real: PathBuf,
    secret: bool,
    found: bool,
    original: Option<attachments::What>,
}

/// A file that came here, where it is kept, and what it was said to be.
#[derive(Clone)]
pub(in crate::tower) struct Kept {
    pub(super) path: PathBuf,
    pub(super) file: PeerFile,
}

/// A message held for his approval of the secret file it names: the card, and what it would let go.
pub(in crate::tower) struct Hold {
    permit: String,
    files: Vec<String>,
}

/// Only an original delivered to this chat can leave the attachment store.
/// A preview, partial upload or a different chat's file is not authority to send.
async fn received_media(app: &App, agent: &str, real: &Path) -> Option<attachments::What> {
    let own = config::dir();
    let root = airband_io::files::real_path(&own).ok()?.join("attachments");
    let dir = real.parent()?;
    let id = dir.file_name()?.to_str()?;
    if dir.parent()? != root || !attachments::hex(id) {
        return None;
    }
    let name = airband_io::files::read_text(&dir.join(".whole")).ok()??;
    let path = own.join("attachments").join(id).join(&name);
    if attachments::safe(&name) != name || dir.join(&name) != real || airband_io::files::real_path(&path).ok()? != real {
        return None;
    }
    let kind = attachments::what(real);
    let preview = match kind {
        attachments::What::Image => pictures::copy_id(&path),
        attachments::What::Video => None,
        attachments::What::Other => return None,
    };
    if app.read().log.iter().rev().any(|e| e.his && e.to_agents.iter().any(|a| a == agent)
        && (e.pictures.iter().any(|p| p.video.as_ref().is_some_and(|v| v.id == id) || Some(&p.id) == preview.as_ref())
            || e.files.iter().any(|f| f.id.as_deref() == Some(id)))) {
        return Some(kind);
    }
    // The original can outlive the recent chat kept in memory.
    let (agent, id) = (agent.to_owned(), id.to_owned());
    // the column that says the user wrote the line, by its name alone
    let own = "his";
    let sql = format!(
        "select exists(select 1 from messages where {own} = 1
         and (instr(pictures, ?1) or instr(files, ?1) or instr(pictures, ?2))
         and exists(select 1 from json_each(to_agents) where value = ?3)
         and (exists(select 1 from json_each(pictures) where json_extract(value,'$.video.id') = ?1 or json_extract(value,'$.id') = ?2)
           or exists(select 1 from json_each(files) where json_extract(value,'$.id') = ?1)))");
    app.db(move |store| store.conn().query_row(&sql,
        rusqlite::params![id, preview, agent], |r| r.get::<_, bool>(0)).unwrap_or(false)).await.then_some(kind)
}

/// Look at the files an agent named for a message: each must be there, be no larger than [`FILE_MOST`], and not
/// be private tower data, and all of them together no more than [`TRANSFER_MOST`]. The first that cannot go says why,
/// and nothing goes. One from where his secrets live, or `marked` by the agent, makes it a secret transfer: every
/// file of it is then marked secret.
pub(super) async fn named(app: &App, agent: &str, cwd: Option<&Path>, files: &[String], marked: bool) -> Result<Vec<Named>, Refused> {
    if let Some(past) = files.get(SHARE_MOST) {
        return Err(Refused::File { file: past.clone(), why: NotShared::TooMany });
    }
    let (home, own) = (config::home(), config::dir());
    let (mut found, mut total) = (Vec::new(), 0u64);
    for file in files.iter().map(|f| f.trim()) {
        let no = |why: NotShared| Refused::File { file: file.to_string(), why };
        let mut original = None;
        let (real, secret) = match sent::look(Path::new(file), cwd, &home, &own).map_err(no)? {
            sent::Looked::Plain(real) => (real, false),
            sent::Looked::Secret(real) => (real, true),
            sent::Looked::Ours(real) => {
                original = Some(received_media(app, agent, &real).await.ok_or_else(|| no(NotShared::Private))?);
                (real, false)
            }
        };
        let bytes = airband_io::files::metadata(&real).map_err(|_| no(NotShared::Unreadable))?.len();
        if bytes > MOST {
            return Err(no(NotShared::TooLarge));
        }
        total += bytes;
        found.push(Named { as_named: file.to_string(), real, secret, found: secret, original });
    }
    if total > TRANSFER_MOST {
        return Err(Refused::TooMuch { bytes: total, most: TRANSFER_MOST });
    }
    if marked || found.iter().any(|n| n.secret) {
        found.iter_mut().for_each(|n| n.secret = true);
    }
    Ok(found)
}

impl Named {
    /// It goes in a secret transfer.
    pub(super) fn secret(&self) -> bool {
        self.secret
    }
}

/// The first file among those named that is from where his secrets live, as the agent named it.
pub(super) fn first_secret(named: &[Named]) -> Option<&str> {
    named.iter().find(|n| n.found).map(|n| n.as_named.as_str())
}

/// Each file as the log may say it: a hash of its name, and its size.
fn in_log(files: &[PeerFile]) -> String {
    static SALT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let salt = SALT.get_or_init(|| config::random_hex(16));
    let one = |f: &PeerFile| {
        let hash = Sha256::new().chain_update(salt.as_bytes()).chain_update(f.name.as_bytes()).finalize();
        format!("#{} {} KB", &airband_core::encode::hex(&hash)[..8], f.bytes.div_ceil(1024))
    };
    files.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// Copy each file named and offer it to `pair`: a secret one held until he allows it. Slow (copies and hashes);
/// nothing is held locked meanwhile. One that cannot be copied takes back what was offered, and says why.
pub(super) async fn offer_all(app: &App, pair: &str, named: &[Named]) -> Result<Vec<PeerFile>, Refused> {
    let mut offered = Vec::new();
    for n in named {
        match offer(app, pair, n).await {
            Ok(file) => offered.push(file),
            Err(why) => {
                take_back(app, &offered);
                return Err(Refused::File { file: n.as_named.clone(), why });
            }
        }
    }
    let bytes: u64 = offered.iter().map(|f| f.bytes).sum();
    log(format!("{}: offered {} files ({} KB){}: {}", tag(pair), offered.len(), bytes / 1024, if offered.iter().any(|f| f.secret) { ", secret" } else { "" }, in_log(&offered)));
    Ok(offered)
}

/// Copy one file into a folder of its own, counting and hashing it as it goes, and offer it to `pair`.
async fn offer(app: &App, pair: &str, n: &Named) -> Result<PeerFile, NotShared> {
    let id = config::random_hex(12);
    let dir = outgoing().join(&id);
    let name = attachments::safe(&n.real.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default());
    let (from, to, secret) = (n.real.clone(), dir.join(&name), n.secret);
    let copied = {
        let (dir, to) = (dir.clone(), to.clone());
        tokio::task::spawn_blocking(move || -> std::io::Result<(u64, String, attachments::What)> {
            airband_io::files::private_folder(&dir)?;
            let (bytes, sha256) = copy_hashing(&from, &to, secret)?;
            Ok((bytes, sha256, attachments::what(&to)))
        })
        .await
    };
    let (bytes, sha256, what) = match copied {
        Ok(Ok(got)) => got,
        _ => {
            airband_io::files::remove_folder(&dir).ok();
            return Err(NotShared::Unreadable);
        }
    };
    if n.original.is_some_and(|kind| kind != what) {
        airband_io::files::remove_folder(&dir).ok();
        return Err(NotShared::Private);
    }
    if bytes > MOST {
        airband_io::files::remove_folder(&dir).ok();
        return Err(NotShared::TooLarge);
    }
    let kind = match what {
        attachments::What::Image => FileKind::Picture,
        attachments::What::Video => FileKind::Video,
        attachments::What::Other => FileKind::File,
    };
    app.peers.with(|st| st.offered.insert(id.clone(), Offered { pair: pair.into(), path: to, secret, held: secret, check: None }));
    Ok(PeerFile { id, name, bytes, sha256, kind, secret, approval: None })
}

/// Take back what was offered and clear its copies: a message that did not go, or a secret he did not allow.
pub(super) fn take_back(app: &App, files: &[PeerFile]) {
    let gone: Vec<PathBuf> = app.peers.with(|st| files.iter().filter_map(|f| st.offered.remove(&f.id)).map(|o| o.path).collect());
    for path in gone {
        if let Some(dir) = path.parent() {
            airband_io::files::remove_folder(dir).ok();
        }
    }
}

/// A new file to write into, readable only by its owner from the moment it is made: on Windows, only this
/// account (`win::only_me`) for a secret one, before any of it is written.
fn new_file(path: &Path, secret: bool) -> std::io::Result<std::fs::File> {
    let file = airband_io::files::appending(path)?;
    #[cfg(windows)]
    if secret {
        crate::win::only_me(path).map_err(std::io::Error::other)?;
    }
    #[cfg(not(windows))]
    let _ = secret;
    Ok(file)
}

/// Copy a file, a part at a time, counting and hashing what was copied: so the bytes named are the bytes that go,
/// whatever happens to the file after.
fn copy_hashing(from: &Path, to: &Path, secret: bool) -> std::io::Result<(u64, String)> {
    let mut out = new_file(to, secret)?;
    let (mut hash, mut at) = (Sha256::new(), 0u64);
    loop {
        let part = airband_io::files::read_part(from, at, READ_AT_ONCE)?;
        if part.is_empty() {
            break;
        }
        hash.update(&part);
        out.write_all(&part)?;
        at += part.len() as u64;
        if at > MOST {
            return Err(std::io::Error::other("larger than may be sent"));
        }
    }
    out.sync_all()?;
    Ok((at, airband_core::encode::hex(&hash.finalize())))
}

/// Only a file this tower put on its own answer can be offered again.
/// Requests from a peer, secret transfers and pending approvals are never restored.
pub(super) fn restore_answer(st: &mut State, pair: &str, pending: &[PeerFile], reply: Option<&a2a::Message>) {
    let sent = reply.and_then(|m| m.said_by::<Attached>(FILES));
    for f in pending.iter().chain(sent.iter().flat_map(|a| &a.files)) {
        if f.secret || f.approval.is_some() || f.bytes > MOST || f.id.len() != 24
            || !f.id.bytes().all(|b| b.is_ascii_hexdigit()) || attachments::safe(&f.name) != f.name {
            continue;
        }
        st.offered.entry(f.id.clone()).or_insert_with(|| Offered {
            pair: pair.into(), path: outgoing().join(&f.id).join(&f.name), secret: false, held: false,
            check: Some((f.bytes, f.sha256.clone())),
        });
    }
}

/// Check the staged copy on first use, off the tower's main loop. A restart
/// must not extend its life, follow a redirected path or offer changed bytes.
fn unchanged(path: &Path, bytes: u64, digest: &str) -> Option<()> {
    use airband_io::files::{age, for_reading, real_path};
    use std::io::Read;
    let relative = path.strip_prefix(config::dir()).ok()?;
    if real_path(path).ok()? != real_path(&config::dir()).ok()?.join(relative) || age(path)? >= OFFERED_FOR {
        return None;
    }
    let mut file = for_reading(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() != bytes { return None }
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut left = bytes;
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 { break }
        left = left.checked_sub(read as u64)?;
        hash.update(&buffer[..read]);
    }
    (left == 0 && airband_core::encode::hex(&hash.finalize()) == digest).then_some(())
}

/// `POST /v1/peer/file`: one part of a file this computer offered the pair asking, and no other. A secret one is
/// given only once he allowed it; its copy is cleared once all of it was given.
pub(super) async fn serve(app: &App, pair: &str, ask: &FilePartAsk) -> Result<PicturePart, Refusal> {
    let (path, secret, check) = app.peers.look(|st| st.offered.get(&ask.id).filter(|o| o.pair == pair && !o.held)
        .map(|o| (o.path.clone(), o.secret, o.check.clone()))).ok_or(Refusal::Gone)?;
    if let Some((bytes, digest)) = check {
        let copy = path.clone();
        tokio::task::spawn_blocking(move || unchanged(&copy, bytes, &digest)).await.ok().flatten().ok_or(Refusal::Gone)?;
        app.peers.with(|st| {
            let o = st.offered.get_mut(&ask.id).filter(|o| o.pair == pair && o.path == path && !o.held && !o.secret)?;
            o.check = None;
            Some(())
        }).ok_or(Refusal::Gone)?;
    }
    let from = usize::try_from(ask.from).map_err(|_| Refusal::Gone)?;
    let part = pictures::part_of(&path, from, Say::FileUnread)?;
    if part.done && secret {
        app.peers.with(|st| st.offered.remove(&ask.id));
        if let Some(dir) = path.parent() {
            airband_io::files::remove_folder(dir).ok();
        }
    }
    Ok(part)
}

/// One part of a file another computer (or this one, for an agent here) offered, asked for over the pair's
/// channel.
async fn part_from(app: &Arc<App>, pair: &str, id: &str, from: u64) -> Result<PicturePart, String> {
    let ask = FilePartAsk { id: id.into(), from };
    // an agent here: this tower offered it, and gives it as it would give it to another computer
    if pair == outbound::HERE {
        if !app.cfg().peers_on {
            return Err("messages between agents are off".into());
        }
        return serve(app, outbound::HERE, &ask).await.map_err(|no| format!("{no:?}"));
    }
    let (method, path) = (<peer::at::File as Endpoint>::METHOD, <peer::at::File as Endpoint>::PATH);
    let to = app.cfg().peers.iter().find(|p| p.pair() == pair).cloned().ok_or("that computer is no longer linked")?;
    let (status, answer) = outbound::call(app, &to, method, path, serde_json::to_value(ask).unwrap_or_default()).await.map_err(|e| format!("{e:?}"))?;
    if status != 200 {
        return Err(format!("it answered {status}"));
    }
    serde_json::from_value(answer).map_err(|e| e.to_string())
}

/// Fetch the files a message (or an answer) named from the pair that offered them, into the folder of task
/// `task` here, each checked to be all there and the bytes named. One that is not is cleared away, and none is
/// told of. A secret one is made readable only by its owner before any of it is written.
///
/// Its future is named, as sendable, rather than left to be worked out: a message's delivery fetches its files
/// from the door that took the message, and between towers in one test that door is this tower's own, so working
/// it out would go round in a circle.
pub(super) fn fetch<'a>(app: &'a Arc<App>, pair: &'a str, task: &'a str, files: &'a [PeerFile]) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<Kept>, String>> + std::marker::Send + 'a>> {
    Box::pin(fetch_all(app, pair, task, files))
}

async fn fetch_all(app: &Arc<App>, pair: &str, task: &str, files: &[PeerFile]) -> Result<Vec<Kept>, String> {
    if files.len() > SHARE_MOST || files.iter().any(|f| f.bytes > MOST) || files.iter().map(|f| f.bytes).sum::<u64>() > TRANSFER_MOST {
        return Err("more, or larger, than one message carries".into());
    }
    if !task.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || task.is_empty() {
        return Err("not a task id".into());
    }
    let dir = inbox().join(task);
    airband_io::files::make_folder(&dir).map_err(|e| e.to_string())?;
    let mut kept = Vec::new();
    for f in files {
        let path = free_name(&dir, &attachments::safe(&f.name));
        match fetch_one(app, pair, f, &path).await {
            Ok(()) => kept.push(Kept { path, file: f.clone() }),
            Err(why) => {
                airband_io::files::remove(&path).ok();
                for k in &kept {
                    airband_io::files::remove(&k.path).ok();
                }
                return Err(why);
            }
        }
    }
    let bytes: u64 = kept.iter().map(|k| k.file.bytes).sum();
    let came: Vec<PeerFile> = kept.iter().map(|k| k.file.clone()).collect();
    log(format!("{}: {} files came for task {} ({} KB){}: {}", tag(pair), kept.len(), short_id(task), bytes / 1024, if came.iter().any(|f| f.secret) { ", secret" } else { "" }, in_log(&came)));
    Ok(kept)
}

async fn fetch_one(app: &Arc<App>, pair: &str, f: &PeerFile, path: &Path) -> Result<(), String> {
    let mut out = new_file(path, f.secret).map_err(|e| e.to_string())?;
    let (mut hash, mut at) = (Sha256::new(), 0u64);
    loop {
        let part = part_from(app, pair, &f.id, at).await?;
        let bytes = airband_core::encode::unbase64(&part.data).ok_or("a part could not be read")?;
        at += bytes.len() as u64;
        if at > f.bytes {
            return Err("more came than was named".into());
        }
        hash.update(&bytes);
        out.write_all(&bytes).map_err(|e| e.to_string())?;
        if part.done || bytes.is_empty() {
            break;
        }
    }
    out.sync_all().map_err(|e| e.to_string())?;
    if at != f.bytes || airband_core::encode::hex(&hash.finalize()) != f.sha256 {
        return Err("what came is not the file named".into());
    }
    Ok(())
}

/// A name in `dir` nothing has yet: `name`, else `name-2`, `name-3` and on, before its ending.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ending) = match name.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() => (stem.to_string(), format!(".{ending}")),
        _ => (name.to_string(), String::new()),
    };
    (2..).map(|n| dir.join(format!("{stem}-{n}{ending}"))).find(|p| !p.exists()).unwrap_or(first)
}

/// A size, as an agent is told it.
fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 { format!("{:.1} MB", bytes as f64 / 1_048_576.0) } else { format!("{} KB", bytes.div_ceil(1024)) }
}

/// What an agent is told of the files that came with a message, or an answer: where each is on this computer,
/// and what it is. Of a secret one, that it is one, and never anything it holds.
pub(super) fn told(kept: &[Kept], answer: bool) -> String {
    if kept.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = kept
        .iter()
        .map(|k| {
            let (path, size) = (k.path.display(), size(k.file.bytes));
            match (k.file.secret, k.file.kind) {
                (true, _) => format!("- {path} (a file that holds secrets, {size}. The user allowed this one to be sent to you, and only its owner can read it here. Use it only as the work needs, and never put what it holds into a message, a commit or a log.)"),
                (false, FileKind::Picture) => format!("- {path} (an image, {size})"),
                (false, FileKind::Video) => format!("- {path} (a video, {size}; you cannot watch it: pull frames out of it to look at)"),
                (false, FileKind::File) => format!("- {path} (a file, {size})"),
            }
        })
        .collect();
    let what = if lines.len() == 1 { "a file" } else { "files" };
    let head = if answer { format!("Its answer came with {what}") } else { format!("It sent {what} with it") };
    format!("\n\n{head}, saved on this computer:\n{}", lines.join("\n"))
}

/// The line in his chat for files that went: who sent what to whom, and of a secret transfer only how many.
/// Nothing for no files.
pub(super) fn transfer(writer: &PeerEnd, reader: &PeerEnd, files: &[PeerFile], answer: bool) -> Option<PeerTransfer> {
    let party = |e: &PeerEnd| PeerParty { computer: e.computer.clone(), agent: e.agent.clone() };
    (!files.is_empty()).then(|| PeerTransfer::of(party(writer), party(reader), files, answer))
}

/// How many files, for the log: nothing for none.
pub(super) fn count(files: &[PeerFile]) -> String {
    if files.is_empty() { String::new() } else { format!(", with {} files", files.len()) }
}

/// The pictures among files that went, to show in his chat as pictures, as a picture an agent sends him is shown.
/// None of a secret transfer.
pub(super) async fn pictures(app: &App, files: &[PeerFile]) -> Vec<Picture> {
    if files.iter().any(|f| f.secret) {
        return Vec::new();
    }
    let paths: Vec<PathBuf> = app.peers.look(|st| files.iter().filter(|f| f.kind == FileKind::Picture && !f.secret).filter_map(|f| st.offered.get(&f.id).map(|o| o.path.clone())).collect());
    if paths.is_empty() {
        return Vec::new();
    }
    tokio::task::spawn_blocking(move || paths.iter().filter_map(|p| pictures::keep(p)).collect()).await.unwrap_or_default()
}

/// What a secret transfer waits on: the card on his phone that names its files, the agent that sends them, the
/// computer and agent they go to and the agent's reason. Only his answer there lets them go: the approval it gives
/// is for these bytes, to this agent, once, and over after its time.
pub(super) struct Asking<'a> {
    pub(super) agent: &'a str,
    pub(super) task: &'a str,
    pub(super) files: &'a [PeerFile],
    /// The agent marked them secret itself.
    pub(super) marked: bool,
    pub(super) reason: &'a str,
    pub(super) from: PeerParty,
    pub(super) to: PeerParty,
    pub(super) team: TeamId,
    pub(super) destination: Destination,
}

/// Put the card to him, and hold the message's files until he answers. The approval's id and when it is over.
pub(super) fn ask_him(app: &Arc<App>, a: Asking<'_>) -> (String, u64) {
    let approval = config::random_hex(8);
    let expires = app.peers.with(|st| {
        st.grants.prune(now_ms());
        st.grants.asked(&approval, &airband_core::peer::files::fingerprint(a.files.iter().map(|f| f.sha256.as_str())), a.destination.clone(), now_ms())
    });
    let card = SecretSend { approval: approval.clone(), files: a.files.iter().map(SecretFile::of).collect(), marked: a.marked, from: a.from.clone(), to: a.to.clone(), reason: a.reason.to_string(), expires };
    let what = match card.files.as_slice() {
        [one] => format!("send the secret file {} ({}) to {} on {}, because: {}", one.name, size(one.bytes), card.to.agent, card.to.computer, card.reason),
        all => format!("send {} secret files ({}; {}) to {} on {}, because: {}", all.len(), all.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", "), size(all.iter().map(|f| f.bytes).sum()), card.to.agent, card.to.computer, card.reason),
    };
    let asker = format!("{} · {}", a.from.computer, a.from.agent);
    let permit_id = config::random_hex(8);
    {
        let mut inner = app.change();
        let entry = config::random_hex(8);
        let request = permit::Request::waiting(&what);
        // The card belongs in the sender's chat. The transfer owns the permit, so the sender
        // can keep working without closing it. Only the full card names the files and the reason.
        inner.record(Entry { id: entry.clone(), from: asker.clone(), agent: Some(a.agent.into()), team: Some(a.team), kind: Some(Kind::NeedsYou), short: Some("Open Airband to review a secret file transfer.".into()), more: true, options: vec![permit::ALLOW.into(), permit::DENY.into()], permit: Some(permit_id.clone()), leave: Some(request), aloud: Aloud::Waiting, full: what, secret_send: Some(card), ..Entry::default() });
        // over when the approval is: the card says so itself, and nothing is sent after
        inner.permits.insert(permit_id.clone(), Permit { always: None, agent_id: String::new(), entry: entry.clone(), decided: None, asked: Instant::now(), polled: Instant::now(), question: None, multiple: false, until: Some(expires / 1000), asker: Some(asker) });
        // with his switch for allowing everything on it is allowed as it comes, and nobody is woken
        if app.cfg().approve_all {
            inner.allow_waiting();
        } else {
            push::consider(app, &mut inner, &entry);
        }
        inner.tell();
    }
    app.peers.with(|st| st.held.insert(a.task.to_string(), Hold { permit: permit_id, files: a.files.iter().map(|f| f.id.clone()).collect() }));
    log(format!("task {}: a secret transfer of {} files waits for the user's approval", short_id(a.task), a.files.len()));
    (approval, expires)
}

/// Wait for his answer to the card for task `task`'s secret transfer. Whether the approval it gave lets these bytes
/// (`fingerprint`) go to `destination` now: allowed, in time, and not used before. From then it is used.
pub(super) async fn approved(app: &Arc<App>, task: &str, approval: &str, fingerprint: &str, destination: &Destination, expires: u64) -> bool {
    let Some(permit_id) = app.peers.look(|st| st.held.get(task).map(|h| h.permit.clone())) else { return false };
    let allowed = loop {
        let left = expires.saturating_sub(now_ms()) / 1000;
        if left == 0 {
            if app.read().permits.get(&permit_id).is_some_and(|p| p.decided.is_none()) {
                app.change().close_permit(&permit_id, permit::Ended::RanOut);
            }
            break false;
        }
        let state = permit::state(app, &permit_id, left.min(airband_core::radio::wire::FeedQuery::WAIT_MOST as u64)).await;
        match state.state {
            agent::Leave::Pending => {
                // taken back meanwhile: the card is over
                if app.peers.look(|st| !st.held.contains_key(task)) {
                    break false;
                }
            }
            agent::Leave::Allow => break true,
            agent::Leave::Deny | agent::Leave::Nobody | agent::Leave::Gone => break false,
        }
    };
    let granted = app.peers.with(|st| {
        if allowed {
            st.grants.allow(approval);
        }
        let granted = st.grants.take(approval, fingerprint, destination, now_ms());
        if granted.is_ok()
            && let Some(hold) = st.held.get(task)
        {
            for id in &hold.files {
                if let Some(o) = st.offered.get_mut(id) {
                    o.held = false;
                }
            }
        }
        st.held.remove(task);
        granted
    });
    log(format!("task {}: the user's approval of a secret transfer: {}", short_id(task), match granted {
        Ok(()) => "allowed".to_string(),
        Err(no) => format!("{no:?}"),
    }));
    granted.is_ok()
}

/// A held message taken back before he answered: its card is over, and its files are not offered.
pub(super) fn let_go(app: &App, task: &str) {
    let Some(hold) = app.peers.with(|st| st.held.remove(task)) else { return };
    if app.read().permits.get(&hold.permit).is_some_and(|p| p.decided.is_none()) {
        app.change().close_permit(&hold.permit, permit::Ended::Gone);
    }
    let files: Vec<PeerFile> = hold.files.iter().map(|id| PeerFile { id: id.clone(), name: String::new(), bytes: 0, sha256: String::new(), kind: FileKind::File, secret: false, approval: None }).collect();
    take_back(app, &files);
}

/// `POST /v1/agent/answer-files`: files to go with the answer an agent here is writing to another agent's task.
/// Never a secret one: an answer goes when the turn ends, with no card to wait on.
pub(in crate::tower) async fn answer_files(app: &Arc<App>, ask: AnswerFiles) -> AnswerTaken {
    let found = {
        let inner = app.read();
        outbound::sender(&inner, &ask.from).map(|(id, _, _)| (id.clone(), inner.find(&id).and_then(|s| s.agent.cwd.clone())))
    };
    let Some((agent, cwd)) = found else { return AnswerTaken::UnknownSender };
    let task = app.peers.look(|st| st.answering(&agent).map(|(id, t)| (id.clone(), t.pair.clone(), t.answer_files.len(), t.answer_files.iter().map(|f| f.bytes).sum::<u64>())));
    let Some((task, pair, already, mut total)) = task else { return AnswerTaken::NoTask };
    let mut outcomes = Vec::new();
    let mut offered = Vec::new();
    for (i, file) in ask.files.iter().enumerate() {
        if already + i >= SHARE_MOST {
            outcomes.push(ShareOutcome::Refused { why: NotShared::TooMany });
            continue;
        }
        let one = match named(app, &agent, cwd.as_deref().map(Path::new), std::slice::from_ref(file), false).await {
            Ok(n) if first_secret(&n).is_some() => Err(NotShared::Private),
            Ok(n) => offer_all(app, &pair, &n).await.map_err(why_of),
            Err(no) => Err(why_of(no)),
        };
        // all of an answer's files together are no more than one message's
        let one = one.and_then(|files| match files.iter().map(|f| f.bytes).sum::<u64>() {
            bytes if total + bytes > TRANSFER_MOST => {
                take_back(app, &files);
                Err(NotShared::TooLarge)
            }
            bytes => {
                total += bytes;
                Ok(files)
            }
        });
        outcomes.push(match one {
            Ok(mut files) => {
                let f = files.remove(0);
                let outcome = match f.kind {
                    FileKind::Picture => ShareOutcome::Picture,
                    FileKind::Video => ShareOutcome::Video,
                    FileKind::File => ShareOutcome::File,
                };
                offered.push(f);
                outcome
            }
            Err(why) => ShareOutcome::Refused { why },
        });
    }
    let kept = app.peers.with(|st| {
        if st.answering(&agent).map(|(id, _)| id) != Some(&task) { return false }
        let Some(t) = st.inbound.get_mut(&task) else { return false };
        t.answer_files.extend(offered.iter().cloned());
        true
    });
    // its turn ended meanwhile: nothing goes
    if !kept {
        take_back(app, &offered);
        return AnswerTaken::NoTask;
    }
    AnswerTaken::Taken { files: outcomes }
}

/// Why one file was refused, from a refusal of the message.
fn why_of(no: Refused) -> NotShared {
    match no {
        Refused::File { why, .. } => why,
        _ => NotShared::Private,
    }
}

/// The files an answer that came named, fetched into this task's folder here: nothing when it named none, and an
/// error when they could not all be had (the answer still goes, and says so).
pub(super) async fn answer_came(app: &Arc<App>, task: &str, pair: &str, answer: &a2a::Task) -> Result<Vec<Kept>, ()> {
    let Some(files) = answer.status.message.as_ref().and_then(|m| m.said_by::<Attached>(FILES)).map(|a| a.files).filter(|f| !f.is_empty()) else { return Ok(Vec::new()) };
    if !answer.status.state.ended() {
        return Ok(Vec::new());
    }
    fetch(app, pair, task, &files).await.map_err(|why| log(format!("{}: the files with the answer to task {} did not come: {}", tag(pair), short_id(task), airband_core::prose::clip(&why, 120))))
}
