//! Files an agent sends him on purpose (`POST /v1/agent/share`): the `send_to_user` tool of `airband mcp`, which
//! every coding tool here has, and the pictures and files an agent driven over the Agent Client Protocol puts in
//! what it says (`acp.rs`). A picture is shown as one, a video by its first frame and plays, and any other file
//! goes as a chip in the line that he opens on his phone, fetched in parts through the same sealed channel as
//! everything else.
//!
//! With a caption they go to him at once, in a line of their own with those words. Without, they wait for the
//! next thing the agent says and go with it; if it says nothing for [`SHARE_ALONE_AFTER_SECS`], or ends its turn
//! with nothing said, they go in a line of their own.
//!
//! What may be sent is one rule ([`fit`]): a file, named by a whole path or one from the agent's own folder,
//! that is not where his keys and secrets live. Names and paths never go in the log: counts and sizes only.
use super::*;
use airband_core::agent::{NotShared, SHARE_ALONE_AFTER_SECS, SHARE_MOST, Share, ShareGoes, ShareOutcome, Shared};
use airband_core::radio::{Picture, SentFile};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// What an agent sent him that waits for the next thing it says.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Sending {
    pub(super) pictures: Vec<Picture>,
    pub(super) files: Vec<SentFile>,
    /// Which share last added to what waits: the wait that ends sends only what is still that share's.
    #[serde(default)]
    pub(super) batch: u64,
}

impl Sending {
    pub(super) fn is_empty(&self) -> bool {
        self.pictures.is_empty() && self.files.is_empty()
    }
}

/// The file an agent named, by its real path (links and `..` followed), when it may be sent: a whole path, or
/// one from its own folder `cwd`. Never one where his keys and secrets live ([`private`]), whoever asks and
/// however it is named: the name it was given and the file it really is are both looked at.
pub(super) fn fit(named: &Path, cwd: Option<&Path>, home: &Path, own: &Path) -> Result<PathBuf, NotShared> {
    match look(named, cwd, home, own)? {
        Looked::Plain(real) => Ok(real),
        Looked::Secret(_) | Looked::Ours(_) => Err(NotShared::Private),
    }
}

/// What a file an agent named is, by the one rule [`fit`] keeps: one that may go, one from where his keys and
/// secrets live (which goes to another agent only with his approval, `peers::files`), or one of airband's own,
/// which only peers may check for a received media attachment: its keys are what let his radio, and only his radio, approve anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Looked {
    Plain(PathBuf),
    Secret(PathBuf),
    Ours(PathBuf),
}

/// Look at the file an agent named ([`Looked`]). One that is not there, or is a folder, is [`NotShared::NotThere`]
/// (a dotfile that is not there is still [`NotShared::Private`], as it always was).
pub(super) fn look(named: &Path, cwd: Option<&Path>, home: &Path, own: &Path) -> Result<Looked, NotShared> {
    let decoded = named.to_str().filter(|s| s.len() >= 7 && s[..7].eq_ignore_ascii_case("file://")).and_then(pictures::local_path);
    let named = decoded.as_deref().unwrap_or(named);
    let path = match cwd {
        _ if named.is_absolute() => named.to_path_buf(),
        Some(cwd) => cwd.join(named),
        None => return Err(NotShared::NotThere),
    };
    let Some(real) = airband_io::files::real_path(&path).ok().filter(|p| p.is_file()) else {
        return Err(if dotted(&path) { NotShared::Private } else { NotShared::NotThere });
    };
    let real_or_as_is = |p: &Path| airband_io::files::real_path(p).unwrap_or_else(|_| p.to_path_buf());
    if real.starts_with(real_or_as_is(own)) {
        return Ok(Looked::Ours(real));
    }
    if dotted(&path) || private(&real, home, own, &pictures::temporary_folders()) { Ok(Looked::Secret(real)) } else { Ok(Looked::Plain(real)) }
}

/// A file whose name starts with a dot: `.env`, `.netrc`, `.npmrc`, `.pgpass`, the files that hold keys.
fn dotted(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))
}

/// The endings of files that are keys, wherever they are: a private key or certificate (`.pem`, `.key`, `.p8`,
/// `.p12`, `.pfx`), a token kept as a file (`.token`), and a keychain.
const KEY_ENDINGS: &[&str] = &["pem", "key", "p8", "p12", "pfx", "token", "keychain", "keychain-db"];

/// A file that is a key by its ending ([`KEY_ENDINGS`]), in any case.
fn a_key(path: &Path) -> bool {
    path.extension().is_some_and(|e| KEY_ENDINGS.iter().any(|k| e.to_string_lossy().eq_ignore_ascii_case(k)))
}

/// Whether a real path is where his keys and secrets live: a dotfile anywhere; a key by its ending anywhere
/// ([`KEY_ENDINGS`]); anything inside a hidden folder
/// of his home folder (`~/.ssh`, `~/.aws`, `~/.config`, `~/.airband`), his `~/Library` (the Mac's keychains and
/// every app's data) or `~/AppData` (Windows'); and anything inside airband's own folder `own`, wherever that is.
/// The system's temporary folders, where agents write what they make for the moment, are not his secrets' place
/// even where one sits inside such a folder (Windows keeps its own in `~/AppData`).
fn private(real: &Path, home: &Path, own: &Path, temporary: &[PathBuf]) -> bool {
    let real_or_as_is = |p: &Path| airband_io::files::real_path(p).unwrap_or_else(|_| p.to_path_buf());
    if dotted(real) || a_key(real) || real.starts_with(real_or_as_is(own)) {
        return true;
    }
    let home = real_or_as_is(home);
    let scratch = pictures::agent_scratch_folders(&home);
    in_his_private_folder(real, &home)
        && !temporary.iter().map(|t| real_or_as_is(t)).any(|t| real.starts_with(&t) && in_his_private_folder(&t, &home))
        && !pictures::in_agent_scratch(real, &scratch)
}

/// Whether a path is inside a hidden folder of his home folder, his `~/Library` or his `~/AppData`.
fn in_his_private_folder(path: &Path, home: &Path) -> bool {
    let Ok(rest) = path.strip_prefix(home) else { return false };
    // the first folder in his home folder that it is inside, if any (a file in his home folder itself is not)
    let mut parts = rest.components();
    let first = parts.next().map(|c| c.as_os_str().to_string_lossy().into_owned());
    match (first, parts.next()) {
        (Some(first), Some(_)) => first.starts_with('.') || first.eq_ignore_ascii_case("Library") || first.eq_ignore_ascii_case("AppData"),
        _ => false,
    }
}

/// What came of each file, and the files kept to show him.
struct Taken {
    outcomes: Vec<ShareOutcome>,
    pictures: Vec<Picture>,
    files: Vec<SentFile>,
}

/// Look at each file named, and keep the ones that may be sent. Slow (copies, shrinks, frames); nothing is held
/// locked meanwhile.
async fn take_files(app: &Arc<App>, named: &[String], cwd: Option<&Path>) -> Taken {
    let (home, own) = (config::home(), config::dir());
    let mut taken = Taken { outcomes: Vec::new(), pictures: Vec::new(), files: Vec::new() };
    for (i, named) in named.iter().enumerate() {
        if i >= SHARE_MOST {
            taken.outcomes.push(ShareOutcome::Refused { why: NotShared::TooMany });
            continue;
        }
        let kept = match fit(Path::new(named.trim()), cwd, &home, &own) {
            Ok(real) => app.attachments.adopt(&real).await,
            Err(why) => Err(why),
        };
        taken.outcomes.push(match kept {
            Ok(attachments::Adopted::Picture(p)) => {
                taken.pictures.push(p);
                ShareOutcome::Picture
            }
            Ok(attachments::Adopted::Video(p)) => {
                taken.pictures.push(p);
                ShareOutcome::Video
            }
            Ok(attachments::Adopted::File(f)) => {
                taken.files.push(f);
                ShareOutcome::File
            }
            Err(why) => ShareOutcome::Refused { why },
        });
    }
    taken
}

/// `POST /v1/agent/share`: the files an agent here sends him.
pub(super) async fn share(app: &Arc<App>, ask: Share) -> Shared {
    let found = {
        let inner = app.read();
        peers::sender(&inner, &ask.from).and_then(|(id, _, _)| {
            let s = inner.find(&id)?;
            let can_ping = inner.can_ping_user(&id);
            let lead = inner.effective_parent(&id);
            Some((id, s.agent.cwd.clone(), can_ping, lead))
        })
    };
    let Some((agent_id, cwd, can_ping, lead)) = found else { return Shared::UnknownSender };
    if !can_ping {
        let why = match lead {
            Some(lead) => format!("Direct user messaging is off for this agent; send files or updates to {lead} instead."),
            None => "Direct user messaging is off for this agent under its team org rules.".into(),
        };
        return Shared::Refused { why };
    }
    let taken = take_files(app, &ask.files, cwd.as_deref().map(Path::new)).await;
    let refused = taken.outcomes.iter().filter(|o| matches!(o, ShareOutcome::Refused { .. })).count();
    let caption = ask.caption.map(|c| c.trim().to_string()).filter(|c| !c.is_empty());
    let bytes: u64 = taken.files.iter().map(|f| f.bytes).sum::<u64>() + taken.pictures.iter().map(|p| p.bytes as u64).sum::<u64>();
    // the log has how many and how large, never what they are called or where they are
    log(format!("{}: sent {} pictures and {} files ({} KB), {refused} refused", short_id(&agent_id), taken.pictures.len(), taken.files.len(), bytes / 1024));
    // A caption on its own is the next thing the agent says. A caption for refused files is not.
    let words_only = caption.is_some() && ask.files.iter().all(|f| f.trim().is_empty());
    if taken.pictures.is_empty() && taken.files.is_empty() && !words_only {
        return Shared::Taken { files: taken.outcomes, goes: ShareGoes::Nothing };
    }
    let mut inner = app.change();
    let Some(s) = inner.session(&agent_id) else { return Shared::UnknownSender };
    s.sending.pictures.extend(taken.pictures);
    s.sending.files.extend(taken.files);
    if let Some(caption) = caption {
        send_alone(&mut inner, &agent_id, Some(caption));
        inner.tell();
        return Shared::Taken { files: taken.outcomes, goes: ShareGoes::Now };
    }
    // Taking the pictures empties Sending, but its timer can still wake up. Never reuse that
    // timer's number for the next share, even if this session has started again.
    static NEXT_BATCH: AtomicU64 = AtomicU64::new(1);
    let batch = NEXT_BATCH.fetch_add(1, Ordering::Relaxed);
    s.sending.batch = batch;
    drop(inner);
    let (app2, wait) = (app.clone(), alone_after());
    app.tasks.now("files an agent sent, waiting for its next words", async move {
        tokio::time::sleep(wait).await;
        let mut inner = app2.change();
        if inner.find(&agent_id).is_some_and(|s| s.sending.batch == batch && !s.sending.is_empty()) {
            send_alone(&mut inner, &agent_id, None);
            inner.tell();
        }
    });
    Shared::Taken { files: taken.outcomes, goes: ShareGoes::WithNextMessage }
}

/// How long files with no caption wait for the agent's next words.
fn alone_after() -> Duration {
    #[cfg(test)]
    if let Some(d) = tests::ALONE_AFTER.with(|d| d.get()) {
        return d;
    }
    Duration::from_secs(SHARE_ALONE_AFTER_SECS)
}

/// What an agent sent him that waited for its next words, taken to go with them.
pub(super) fn take_waiting(inner: &mut Inner, agent_id: &str) -> Sending {
    inner.session(agent_id).map(|s| std::mem::take(&mut s.sending)).unwrap_or_default()
}

/// What an agent sent him, in a line of its own: with its caption, or else by the files' names.
pub(super) fn send_alone(inner: &mut Inner, agent_id: &str, caption: Option<String>) {
    let sending = take_waiting(inner, agent_id);
    if sending.is_empty() && caption.is_none() {
        return;
    }
    let no_words = caption.is_none();
    let text = caption.unwrap_or_else(|| sending.files.iter().map(|f| f.name.clone()).collect::<Vec<_>>().join(", "));
    if let Some(id) = intake::enqueue_with(inner, agent_id, false, text, Some(Kind::Report), sending.pictures, sending.files, None) {
        // The file names (or nothing for pictures) are already the whole caption. Never ask
        // a model what the agent meant by them. Use the line as recorded, after redaction.
        if no_words && let Some(e) = inner.log.iter_mut().rev().find(|e| e.id == id) {
            e.more = e.more_to_read();
            e.short = Some(e.line());
        }
        crate::tower::engine::reporting::remember(&mut inner.meant, &id);
    }
}

/// Older towers could ask for a summary of an empty picture caption. Refresh only the derived
/// text on those reports so radios that cached it get the correction with the same attachments.
pub(super) fn clear_empty_summaries(inner: &mut Inner) {
    let mut changed = Vec::new();
    for e in &mut inner.log {
        if e.kind == Some(Kind::Report) && e.agents_own_words() && e.note.is_none() && !e.pictures.is_empty()
            && e.full.trim().is_empty() && e.short.as_ref().is_some_and(|s| !s.is_empty())
        {
            e.short = Some(String::new());
            e.more = false;
            e.read = None;
            e.detail = None;
            e.background = false;
            changed.push(e.id.clone());
        }
    }
    for id in changed {
        inner.touch(&id);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    thread_local!(pub(super) static ALONE_AFTER: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) });

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("airband-sent-{name}-{}", config::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        airband_io::files::real_path(&dir).unwrap()
    }

    #[test]
    fn a_file_in_its_folder_or_named_whole_may_be_sent_and_none_where_his_secrets_live() {
        let home = folder("home");
        let own = home.join(".airband");
        let project = home.join("code").join("shop");
        for dir in [&own, &project.join("out"), &project.join(".playwright"), &home.join(".ssh"), &home.join(".config").join("gh"), &home.join("Library").join("Keychains"), &home.join("AppData").join("Roaming")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let put = |p: PathBuf| {
            std::fs::write(&p, b"x").unwrap();
            p
        };
        let chart = put(project.join("out").join("chart.png"));
        let shot = put(project.join(".playwright").join("shot.png"));
        let notes = put(home.join("notes.txt"));
        let key = put(home.join(".ssh").join("id_ed25519"));
        let token = put(home.join(".config").join("gh").join("hosts.yml"));
        let keychain = put(home.join("Library").join("Keychains").join("login.keychain-db"));
        let appdata = put(home.join("AppData").join("Roaming").join("token.json"));
        let env = put(project.join(".env"));
        let config = put(own.join("config.json"));
        let keys: Vec<PathBuf> = ["signing.p8", "ios.p12", "server.KEY", "github.token", "cert.pem"].iter().map(|k| put(project.join(k))).collect();
        let fit = |named: &Path, cwd: Option<&Path>| fit(named, cwd, &home, &own);
        // from its folder, by a path from there or a whole one; a hidden folder of the project's own is its work
        assert_eq!(fit(Path::new("out/chart.png"), Some(&project)), Ok(chart.clone()));
        assert_eq!(fit(&chart, None), Ok(chart.clone()));
        assert_eq!(fit(&shot, Some(&project)), Ok(shot));
        // a file in his home folder itself, named whole
        assert_eq!(fit(&notes, Some(&project)), Ok(notes));
        // never where his keys live, however it is named
        for secret in [&key, &token, &keychain, &appdata, &env, &config].into_iter().chain(&keys) {
            assert_eq!(fit(secret, Some(&project)), Err(NotShared::Private), "{}", secret.display());
        }
        // looked at for another agent: a secret is found as one, by its real path, to go only with his approval;
        // airband's own folder is never even that
        assert_eq!(look(Path::new(".env"), Some(&project), &home, &own), Ok(Looked::Secret(env.clone())));
        assert_eq!(look(&key, Some(&project), &home, &own), Ok(Looked::Secret(key.clone())));
        assert_eq!(look(&keys[0], None, &home, &own), Ok(Looked::Secret(keys[0].clone())));
        assert_eq!(look(&config, Some(&project), &home, &own), Ok(Looked::Ours(airband_io::files::real_path(&config).unwrap())));
        assert_eq!(look(Path::new("out/chart.png"), Some(&project), &home, &own), Ok(Looked::Plain(chart.clone())));
        assert_eq!(look(Path::new(".missing"), Some(&project), &home, &own), Err(NotShared::Private));
        assert_eq!(fit(Path::new("../../.ssh/id_ed25519"), Some(&project)), Err(NotShared::Private), "out by ..");
        assert_eq!(fit(Path::new(".env"), Some(&project)), Err(NotShared::Private));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&key, project.join("key.txt")).unwrap();
            assert_eq!(fit(Path::new("key.txt"), Some(&project)), Err(NotShared::Private), "a link to a key is the key");
            std::os::unix::fs::symlink(&chart, project.join(".hidden-link")).unwrap();
            assert_eq!(fit(Path::new(".hidden-link"), Some(&project)), Err(NotShared::Private), "named as a dotfile");
        }
        // nothing there, a folder, and a path from a folder that is not known
        assert_eq!(fit(Path::new("missing.png"), Some(&project)), Err(NotShared::NotThere));
        assert_eq!(fit(&project, None), Err(NotShared::NotThere));
        assert_eq!(fit(Path::new("out/chart.png"), None), Err(NotShared::NotThere));
        // a temporary folder inside his AppData (as Windows keeps it) is where agents write, not where keys live;
        // the rest of AppData is still his
        let temp = home.join("AppData").join("Local").join("Temp");
        std::fs::create_dir_all(&temp).unwrap();
        let made = put(temp.join("shot.png"));
        assert!(!private(&made, &home, &own, std::slice::from_ref(&temp)));
        assert!(private(&appdata, &home, &own, std::slice::from_ref(&temp)));
        assert!(private(&made, &home, &own, &[]));
        // a temporary folder that holds his home folder (as a test's does) frees nothing inside it
        assert!(private(&key, &home, &own, std::slice::from_ref(&home)));
        // an agent's scratch/artifact folder under its tool data directory may be shared, while tool tokens,
        // dotfiles, keys, and internal dot-folders inside it stay private
        let brain = crate::adapters::tools::antigravity_cli::brain_under(&home);
        let scratch = brain.join("conv-1").join("scratch");
        let internal = brain.join("conv-1").join(".system_generated").join("logs");
        let agy_state = brain.parent().unwrap().to_path_buf();
        for dir in [&scratch, &internal] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let brain_shot = put(scratch.join("render.png"));
        let brain_key = put(scratch.join("secret.pem"));
        let brain_dot = put(scratch.join(".env"));
        let brain_log = put(internal.join("transcript.jsonl"));
        let agy_token = put(agy_state.join("antigravity-oauth-token-unified"));
        assert_eq!(fit(&brain_shot, Some(&project)), Ok(airband_io::files::real_path(&brain_shot).unwrap()));
        let uri = format!("file:///{}", brain_shot.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
        assert_eq!(fit(Path::new(&uri), Some(&project)), Ok(airband_io::files::real_path(&brain_shot).unwrap()));
        for secret in [&brain_key, &brain_dot, &brain_log, &agy_token] {
            assert_eq!(fit(secret, Some(&project)), Err(NotShared::Private), "{}", secret.display());
        }
        std::fs::remove_dir_all(&home).ok();
    }

    /// An agent's tower, a session for it in `cwd`, and a picture, a PDF and a key in that folder.
    fn setup(name: &str) -> (Arc<App>, String, PathBuf) {
        let app = crate::tower::http::tests::app(name);
        let home = config::home();
        let project = home.join("code").join(name);
        std::fs::create_dir_all(&project).unwrap();
        let project = airband_io::files::real_path(&project).unwrap();
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png).write_image(&[200u8; 12 * 8 * 3], 12, 8, image::ExtendedColorType::Rgb8).unwrap();
        std::fs::write(project.join("chart.png"), png).unwrap();
        std::fs::write(project.join("Q3 report.pdf"), b"%PDF-1.7\n%%EOF\n").unwrap();
        std::fs::write(project.join(".env"), b"KEY=secret").unwrap();
        let ev = AgentEvent::new(Agent { cwd: Some(project.display().to_string()), name: Some("shop".into()), ..crate::adapters::agent_with("ag-1", "test") }, Event::Checkin);
        intake::take(&app, ev).unwrap();
        (app, "ag-1".into(), project)
    }
    use image::ImageEncoder;

    fn asked(files: &[&str], caption: Option<&str>) -> Share {
        Share { from: airband_core::peer::local::Sender { agent: Some("ag-1".into()), ..Default::default() }, files: files.iter().map(|f| f.to_string()).collect(), caption: caption.map(String::from) }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn files_go_with_the_next_thing_it_says_and_the_log_has_no_names() {
        let (app, id, _) = setup("share-next");
        crate::tower::logged::take();
        let shared = share(&app, asked(&["chart.png", "Q3 report.pdf", ".env", "gone.txt"], None)).await;
        assert_eq!(
            shared,
            Shared::Taken { files: vec![ShareOutcome::Picture, ShareOutcome::File, ShareOutcome::Refused { why: NotShared::Private }, ShareOutcome::Refused { why: NotShared::NotThere }], goes: ShareGoes::WithNextMessage }
        );
        assert!(!app.read().log.iter().any(|e| e.agent.as_deref() == Some(id.as_str())), "nothing goes before it speaks");
        let ev = AgentEvent::new(app.read().find(&id).unwrap().agent.clone(), Event::Said { text: "Here is the chart and the report.".into(), kind: None, turn: None });
        intake::take(&app, ev).unwrap();
        let line = app.read().log.iter().rev().find(|e| e.agent.as_deref() == Some(id.as_str())).cloned().unwrap();
        assert_eq!(line.full, "Here is the chart and the report.");
        assert_eq!(line.pictures.len(), 1);
        assert_eq!(line.files.len(), 1);
        let file = &line.files[0];
        assert_eq!((file.name.as_str(), file.bytes), ("Q3-report.pdf", 15));
        // his phone fetches it by its id, whole
        let part = app.attachments.file_part(file.id.as_deref().unwrap(), 0).unwrap();
        assert_eq!(airband_core::encode::unbase64(&part.data).unwrap(), b"%PDF-1.7\n%%EOF\n");
        assert!(part.done);
        assert!(app.read().find(&id).unwrap().sending.is_empty(), "sent once");
        let logged = crate::tower::logged::take();
        assert!(logged.iter().any(|l| l.contains("sent 1 pictures and 1 files")), "{logged:?}");
        // its own lines: the log is shared with tests running beside this one, whose lines may say anything
        assert!(!logged.iter().filter(|l| l.contains("ag-1")).any(|l| l.contains("report") || l.contains("chart") || l.contains(".env") || l.contains("code/")), "{logged:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn with_a_caption_they_go_at_once_and_an_unknown_agent_sends_nothing() {
        let (app, id, project) = setup("share-now");
        let whole = project.join("Q3 report.pdf").display().to_string();
        assert_eq!(share(&app, asked(&[&whole], Some("The report"))).await, Shared::Taken { files: vec![ShareOutcome::File], goes: ShareGoes::Now });
        let line = app.read().log.iter().rev().find(|e| e.agent.as_deref() == Some(id.as_str())).cloned().unwrap();
        assert_eq!((line.full.as_str(), line.files.len()), ("The report", 1));
        let stranger = Share { from: airband_core::peer::local::Sender { agent: Some("nobody".into()), ..Default::default() }, ..asked(&["chart.png"], None) };
        assert_eq!(share(&app, stranger).await, Shared::UnknownSender);
        let many: Vec<String> = (0..SHARE_MOST + 1).map(|_| "chart.png".to_string()).collect();
        let Shared::Taken { files, .. } = share(&app, asked(&many.iter().map(String::as_str).collect::<Vec<_>>(), Some("lots"))).await else { panic!() };
        assert_eq!(files.last(), Some(&ShareOutcome::Refused { why: NotShared::TooMany }));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_caption_sent_next_goes_with_the_waiting_picture_once() {
        let (app, id, _) = setup("share-caption-next");
        share(&app, asked(&["chart.png"], None)).await;
        // A refused file must not publish its caption or take the waiting picture.
        assert!(matches!(share(&app, asked(&["gone.png"], Some("Wrong picture"))).await, Shared::Taken { goes: ShareGoes::Nothing, .. }));
        let shared = share(&app, asked(&[], Some("The new board."))).await;
        assert_eq!(shared, Shared::Taken { files: vec![], goes: ShareGoes::Now });
        let agent = app.read().find(&id).unwrap().agent.clone();
        intake::take(&app, AgentEvent::new(agent, Event::Stopped { why: None, ended: None, failure: None, resets: None })).unwrap();
        let inner = app.read();
        let lines: Vec<_> = inner.log.iter().filter(|e| e.agent.as_deref() == Some(&id)).collect();
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].full.as_str(), lines[0].pictures.len()), ("The new board.", 1));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_finished_shares_timer_cannot_send_the_next_picture_early() {
        let (app, id, _) = setup("share-timers");
        share(&app, asked(&["chart.png"], None)).await;
        let first = app.read().find(&id).unwrap().sending.batch;
        let agent = app.read().find(&id).unwrap().agent.clone();
        intake::take(&app, AgentEvent::new(agent, Event::Said { text: "First.".into(), kind: None, turn: None })).unwrap();
        share(&app, asked(&["chart.png"], None)).await;
        let inner = app.read();
        let next = &inner.find(&id).unwrap().sending;
        assert!(!next.is_empty());
        assert_ne!(first, next.batch, "the first timer still matches the new picture");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_old_summary_of_an_empty_picture_caption_is_corrected_once() {
        let (app, id, _) = setup("share-kept");
        share(&app, asked(&["chart.png"], None)).await;
        send_alone(&mut app.change(), &id, None);
        share(&app, asked(&["chart.png"], Some("The second board."))).await;
        let mut inner = app.change();
        let mut reports = inner.log.iter_mut().filter(|e| e.agent.as_deref() == Some(&id));
        let first = reports.next().unwrap();
        let (line, rev, pictures) = (first.id.clone(), first.rev, first.pictures.clone());
        first.short = Some("I have nothing new to report.".into());
        first.more = true;
        let second = reports.next().unwrap();
        second.short = Some("Board two.".into());
        let next = second.id.clone();
        clear_empty_summaries(&mut inner);
        let fixed = inner.entry(&line).unwrap();
        assert!(fixed.rev > rev);
        let updated = fixed.rev;
        let message = inner.message(fixed);
        assert!(message.text.is_empty() && !message.long);
        assert_eq!(message.pictures, pictures);
        assert_eq!(inner.entry(&next).unwrap().line(), "Board two.");
        clear_empty_summaries(&mut inner);
        assert_eq!(inner.entry(&line).unwrap().rev, updated);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn with_nothing_said_for_a_while_or_a_turn_ended_silent_they_go_alone() {
        let (app, id, _) = setup("share-alone");
        ALONE_AFTER.with(|d| d.set(Some(Duration::from_millis(50))));
        share(&app, asked(&["Q3 report.pdf"], None)).await;
        let mut waited = 0;
        while !app.read().log.iter().any(|e| e.agent.as_deref() == Some(id.as_str())) && waited < 100 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            waited += 1;
        }
        let line = app.read().log.iter().rev().find(|e| e.agent.as_deref() == Some(id.as_str())).cloned().expect("sent alone after the wait");
        assert_eq!((line.full.as_str(), line.files.len()), ("Q3-report.pdf", 1));
        assert_eq!(line.short.as_deref(), Some("Q3-report.pdf"), "a file name needs no summary");
        // a turn that ends with nothing said sends what waits
        ALONE_AFTER.with(|d| d.set(Some(Duration::from_secs(600))));
        share(&app, asked(&["chart.png"], None)).await;
        let ev = AgentEvent::new(app.read().find(&id).unwrap().agent.clone(), Event::Stopped { why: None, ended: None, failure: None, resets: None });
        intake::take(&app, ev).unwrap();
        let line = app.read().log.iter().rev().find(|e| e.agent.as_deref() == Some(id.as_str())).cloned().unwrap();
        assert_eq!(line.pictures.len(), 1);
        assert_eq!(line.short.as_deref(), Some(""));
        let item = app.read().item(&line);
        assert!(item.full.is_empty());
        let model = edges::models::FakeModel::answers(Ok(r#"{"kind":"report","say":"That agent stopped and sent no message."}"#));
        let summary = judge::summarize_by(&model, &app.cfg(), &item).await.unwrap();
        assert!(summary.say.is_empty());
        assert!(crate::lock::held(&model.heard).is_empty());
    }
}
