//! What he says, kept from its first sample to its last until his computer has it.
//!
//! Each time he talks is a [`Take`]: its sound, written to the phone as it is captured, and how far it has got
//! ([`Stage`]). The sound is written whatever the listening does: a line to the listening service that drops
//! partway does not stop the recording, and the take ends unheard with every sample kept. It is deleted for
//! good on one fact only: his computer took the message made from it (the outbox says so, [`Takes::taken`]), or
//! he let it go ([`Takes::discard`]). Never on a timer, and not when the words come back.
//!
//! ```text
//!  Recording ──▶ Heard ──▶ Sent ──▶ his computer took it: deleted
//!      │           └─────▶ Unsent ──(Try again)──▶ Sent
//!      └───────▶ Unheard ──(Try again)──▶ Hearing ──▶ Heard, or Unheard
//! ```
//!
//! Words that are in an outbox are the outbox's to send again: listening never runs twice for them. A take left
//! partway when the app closed is found when it opens again ([`Takes::open`]) and shown once more, and so is sound
//! found with no take (its list was set aside, or lost): it is kept as not heard, for him to hear again or let
//! go of. Nothing is deleted to make room: past [`KEEP`] he is told, and what to let go of is his to say.
//!
//! The sound leaves the phone only for the listening service he chose. It is never written to a log, and is kept
//! in a folder of the app's own ([`takes_folder`]) that the host protects and leaves out of backups.
use super::*;
use airband_core::audio::{Endpointer, Speech, samples};
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};

/// How much of what he said the phone keeps before he is told it is piling up: this many takes, or this much
/// sound in all (about half an hour). Nothing past it is deleted: every take kept is words his computer has not
/// taken yet. A take is as long as he talks: the microphone stays open until he closes it (or a reply he was
/// asked for ends), and every sample of it is kept. A service that takes a recording of only so long is sent it
/// in pieces ([`crate::hears::transcribe`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Keep {
    pub(crate) takes: usize,
    pub(crate) bytes: u64,
}
pub(crate) const KEEP: Keep = Keep { takes: 20, bytes: 64 * 1024 * 1024 };
/// The longest one take can be: eight hours of sound. The microphone stays open as long as he talks, and nobody
/// talks longer than this in one go; a recording past it was left by something gone wrong (a capture that never
/// ended), and is not played: a computer reading it would run out of memory, and nothing in it is his words.
pub(crate) const LONGEST_SECONDS: u64 = 8 * 60 * 60;
/// The most of a recording read at once to be played ([`Takes::part`]): a host asks for a few seconds at a time.
pub(crate) const PART_MOST: u32 = 1024 * 1024;

/// Can a recording of this many bytes be a take ([`LONGEST_SECONDS`])?
pub(crate) fn could_be_a_take(bytes: u64) -> bool {
    bytes <= LONGEST_SECONDS * u64::from(crate::ears::RATE) * 2
}
/// How much sound is written between flushes to the disk: about a second. A piece written and not yet flushed
/// is still the system's to write if the app is killed.
/// How long a call waits, once his computer has his words, for it to say what came of them before he is told it
/// has them: long enough for routing (including "Who is that for?") to finish and be spoken aloud, while an
/// immediate answer returns at once without waiting.
const ANSWER_WAIT: std::time::Duration = std::time::Duration::from_secs(14);
const FLUSH_EVERY: u64 = crate::ears::RATE as u64 * 2;

/// The folder the sound of what he says is kept in, under the app's own folder: the host makes it its
/// strongest protection that still lets a take be written while the phone is locked (on a call), and leaves it
/// out of backups.
#[uniffi::export]
pub fn takes_folder(data_dir: String) -> String {
    Path::new(&data_dir).join("takes").display().to_string()
}

/// Why what he said was not heard.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Unheard {
    /// The listening service could not be reached.
    Unreachable,
    /// The service said why not, in its own words (it would not take his key, it refused the recording).
    Service { why: String },
    /// The line to it went partway, and could not be made again.
    Dropped,
    /// It did not answer in time.
    TimedOut,
    /// It heard him speak and gave back no words.
    NoWords,
    /// The model on the phone failed, in a sentence naming it.
    Model { why: String },
    /// The model on the phone is still being got ready (its engine's work before first use, minutes the
    /// first time), by its name: it was not run, so it could not keep him waiting with nothing shown.
    NotReady {
        model: String,
        /// His backup was asked first and could not hear it: why, in words for him.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        backup: Option<String>,
    },
    /// The app closed before it was heard.
    Interrupted,
    /// Nothing could listen as things were when he closed the microphone, and why, in words for him.
    Cannot { why: String },
}

impl Unheard {
    /// In words for him.
    pub(crate) fn told(&self) -> String {
        match self {
            Unheard::Unreachable => "Couldn\u{2019}t reach the listening service.".into(),
            Unheard::Service { why } | Unheard::Model { why } | Unheard::Cannot { why } => why.clone(),
            Unheard::NotReady { model, backup: None } => format!("Your words show up once {model} is ready."),
            Unheard::NotReady { model, backup: Some(why) } => format!("The backup couldn\u{2019}t hear it: {why} Your words show up once {model} is ready."),
            Unheard::Dropped => "The line to the listening service dropped.".into(),
            Unheard::TimedOut => "The listening service took too long to answer.".into(),
            Unheard::NoWords => "No words came back.".into(),
            Unheard::Interrupted => "The app closed before it was heard.".into(),
        }
    }
}

/// How far one take has got.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Stage {
    /// The microphone is open and the sound is going to the phone.
    Recording,
    /// Being heard again from the recording, after it was not heard (`was`).
    Hearing { was: Unheard },
    /// Heard, and on its way into an outbox.
    Heard { text: String },
    /// Heard, and not put in any outbox: there was no computer to send it to.
    Unsent { text: String },
    /// In the outbox under the take's id: the outbox sends it, and sends it again.
    Sent { text: String },
    /// Not heard, and why. The recording is whole.
    Unheard { why: Unheard },
}

impl std::fmt::Debug for Stage {
    /// His words are never printed: only how many there are.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let words = |name: &str, text: &str, f: &mut std::fmt::Formatter<'_>| write!(f, "{name}({} characters)", text.chars().count());
        match self {
            Stage::Recording => write!(f, "Recording"),
            Stage::Hearing { was } => write!(f, "Hearing({was:?})"),
            Stage::Heard { text } => words("Heard", text, f),
            Stage::Unsent { text } => words("Unsent", text, f),
            Stage::Sent { text } => words("Sent", text, f),
            Stage::Unheard { why } => write!(f, "Unheard({why:?})"),
        }
    }
}

/// Where his words go, as he aimed them when he spoke: the message he answered, the room and the agent he was
/// looking at, and the agent's message to him that was the newest when the microphone opened. Ids only.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Aim {
    pub(crate) re: Option<String>,
    pub(crate) room: Option<String>,
    pub(crate) agent: Option<String>,
    /// Kept with the take, so words heard later (after the app was away, or heard again) still lean the same way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) began: Option<crate::LastToHim>,
}

/// One time he talked.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Take {
    /// Also the id of the message made from it, in the outbox and in the chat.
    pub(crate) id: String,
    /// When he began, in milliseconds since 1970.
    pub(crate) at: u64,
    pub(crate) aim: Aim,
    pub(crate) stage: Stage,
    /// He was heard speaking in it (by [`Endpointer`]): a take with no speech and no words is nothing he said.
    pub(crate) spoke: bool,
    /// How much sound is kept for it. Read from its file when the app opens.
    #[serde(skip)]
    pub(crate) bytes: u64,
}

/// What `takes.json` holds (`airband.kept.takes/1`; version 0, from before versions, has the same shape).
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct List {
    takes: Vec<Take>,
}
impl airband_core::schema::Versioned for List {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.takes", oldest: 0, newest: 1 };
}
impl airband_io::kept::Keepable for List {}

impl crate::kept::Rejoin for List {
    /// What changed while the file could not be read is newer than what it holds.
    fn rejoin(&mut self, since: List) {
        for t in since.takes {
            match self.takes.iter_mut().find(|have| have.id == t.id) {
                Some(have) => *have = t,
                None => self.takes.push(t),
            }
        }
        self.takes.sort_by_key(|t| t.at);
    }
}

/// How he is told something about what he said, by the host.
pub(crate) type Tell = Arc<dyn Fn(String) + Send + Sync>;

/// Every take on this device: one for the desk and all its radios.
#[derive(Default)]
pub(crate) struct Takes {
    /// Where the sound is kept. Nothing keeps no sound (a test, a terminal, where nothing is recorded).
    folder: Option<PathBuf>,
    list: Mutex<List>,
    keeper: airband_io::kept::Keeper,
    tell: Mutex<Option<Tell>>,
    /// The last few takes his computer took, by id, with what came of each: what a call waits on to tell him
    /// in the car that someone has his words, or to ask him who they are for ([`Takes::wait_settled`]).
    settled: (Mutex<std::collections::VecDeque<(String, Settled)>>, std::sync::Condvar),
    /// Takes he let go of while they were being recorded, by id: when the microphone closes on one, nothing
    /// comes of it and its sound is deleted ([`Takes::let_go_of_recording`]).
    let_go: Mutex<std::collections::HashSet<String>>,
    /// The kind of device the takes are kept on, as he is told it.
    on: crate::engines::DeviceKind,
}

/// What came of words his computer took.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Settled {
    /// They went, or are going, where he meant them (no answer yet).
    Taken,
    /// His computer settled them (delivered, or explained why not): `say` in words.
    Answered { say: String },
    /// His computer could not tell who they are for, and asks him: `say` in words, `question` by its id,
    /// which his answer carries.
    Asked { say: String, question: Option<String> },
}

/// What trying a take again comes to.
#[derive(Debug, PartialEq)]
pub(crate) enum Again {
    /// Hear it again from its recording, then send it as aimed.
    Hear { aim: Aim },
    /// Its words were heard: send them, as aimed.
    Send { text: String, aim: Aim },
    /// Nothing to do: it is being heard or sent already, or it is gone.
    Nothing,
}

impl Takes {
    /// The takes kept in the app's folder `data_dir`: what was left partway when the app last closed is found
    /// and made something he can act on, on this kind of device. Returns what he is to be told when the list
    /// could not be read.
    pub(crate) fn open(data_dir: &str, on: crate::engines::DeviceKind) -> (Takes, Option<String>) {
        let folder = (!data_dir.is_empty()).then(|| PathBuf::from(takes_folder(data_dir.into())));
        let (mut list, keeper, damaged) = crate::kept::open::<List>(crate::kept::file(data_dir, "takes.json"), "What you said that has not gone yet");
        if let Some(folder) = &folder {
            airband_io::files::private_folder(folder).ok();
            recover(&mut list, folder);
        }
        let takes = Takes { folder, list: Mutex::new(List::default()), keeper, tell: Mutex::new(None), settled: Default::default(), let_go: Mutex::default(), on };
        takes.change(|l| *l = list);
        (takes, damaged.map(|d| d.told(on)))
    }

    /// Who is told, from now on.
    pub(crate) fn told_by(&self, tell: Tell) {
        *self.tell.lock().unwrap_or_else(|e| e.into_inner()) = Some(tell);
    }
    fn say(&self, text: String) {
        let tell = self.tell.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(tell) = tell {
            tell(text);
        }
    }

    fn path(&self, id: &str) -> Option<PathBuf> {
        self.folder.as_ref().map(|f| f.join(format!("{id}.pcm")))
    }

    fn change<T>(&self, f: impl FnOnce(&mut List) -> T) -> T {
        let (out, told) = {
            let mut list = self.list.lock().unwrap_or_else(|e| e.into_inner());
            crate::kept::again(&self.keeper, &mut *list);
            let out = f(&mut list);
            (out, crate::kept::told(self.keeper.save(&*list), "What you said is lost if the app closes.", self.on))
        };
        if let Some(told) = told {
            self.say(told);
        }
        out
    }

    /// Move one take on, when it is there.
    fn stage(&self, id: &str, f: impl FnOnce(&mut Take)) {
        self.change(|l| {
            if let Some(t) = l.takes.iter_mut().find(|t| t.id == id) {
                f(t);
            }
        });
    }

    /// Every take, oldest first.
    pub(crate) fn all(&self) -> Vec<Take> {
        self.list.lock().unwrap_or_else(|e| e.into_inner()).takes.clone()
    }
    fn get(&self, id: &str) -> Option<Take> {
        self.list.lock().unwrap_or_else(|e| e.into_inner()).takes.iter().find(|t| t.id == id).cloned()
    }

    /// Is a recording kept for this message?
    pub(crate) fn kept(&self, id: &str) -> bool {
        self.folder.is_some() && self.get(id).is_some()
    }

    /// He has started talking: a new take, its sound written from the first sample. Nothing is deleted for it:
    /// when this is the take that goes past [`KEEP`], he is told how many are waiting.
    pub(crate) fn begin(&self, aim: Aim) -> Recorder {
        let id = random_hex(12);
        let full = self.change(|l| {
            let was = over(l);
            l.takes.push(Take { id: id.clone(), at: now_ms(), aim, stage: Stage::Recording, spoke: false, bytes: 0 });
            (!was && over(l)).then_some(l.takes.len())
        });
        if let Some(n) = full {
            self.say(match self.on {
                // on a PC "your computer" could be this one
                crate::engines::DeviceKind::Pc => format!("This PC is holding {n} unsent recordings. Discard the ones you don't need in the chat."),
                on => format!("{} is holding {n} unsent recordings. Discard the ones you don't need in the chat.", on.your_capital()),
            });
        }
        // the record first, then its file: a file is never without one
        let file = self.path(&id).map(|p| airband_io::files::appending(&p));
        let file = match file {
            Some(Ok(f)) => Some(f),
            Some(Err(e)) => {
                self.say(crate::kept::not_kept_io(&e, self.on));
                None
            }
            None => None,
        };
        Recorder { id, file, end: Endpointer::new(crate::ears::RATE), spoke: false, finished: false, ended: false, bytes: 0, unflushed: 0, on: self.on }
    }

    /// Save an already-recorded 16 kHz mono 16-bit PCM clip (for example from Apple Watch Walkie-Talkie)
    /// as a take ready to transcribe and deliver through the normal listening pipeline.
    pub(crate) fn keep_pcm(&self, pcm16: &[u8], aim: Aim) -> Option<String> {
        if pcm16.is_empty() {
            return None;
        }
        let mut rec = self.begin(aim);
        if rec.file.is_none() {
            self.delete(&rec.id);
            return None;
        }
        if let Some(msg) = rec.keep(pcm16) {
            self.say(msg);
            self.delete(&rec.id);
            return None;
        }
        rec.flush();
        let id = rec.id.clone();
        self.stage(&id, |t| {
            t.spoke = true;
            t.bytes = rec.bytes;
            t.stage = Stage::Unheard { why: Unheard::Interrupted };
        });
        Some(id)
    }

    /// The microphone has closed on a take, and this is what the listening made of it.
    #[cfg(test)]
    pub(crate) fn ended(&self, rec: Recorder, got: crate::ears::Got) -> Listened {
        self.ended_as(&rec.id, rec.spoke, rec.bytes, got)
    }
    /// The same, for the take `id`, with whether he was heard speaking in it and how much sound it has.
    fn ended_as(&self, id: &str, spoke: bool, bytes: u64, got: crate::ears::Got) -> Listened {
        // read and moved on under one lock, so a cancel lands wholly before or wholly after ([`Takes::let_go_of`])
        let mut let_go = self.let_go.lock().unwrap_or_else(|e| e.into_inner());
        // he let it go while he was saying it: nothing he meant to send
        if let_go.remove(id) {
            drop(let_go);
            self.delete(id);
            return Listened::Nothing;
        }
        self.stage(id, |t| (t.spoke, t.bytes) = (spoke, bytes));
        self.settle(id, got, spoke)
    }

    /// Where a take that was heard, or not, goes: words, to be sent; no words with speech in it, unheard; no
    /// words and no speech, nothing he said, and deleted.
    fn settle(&self, id: &str, got: crate::ears::Got, spoke: bool) -> Listened {
        use crate::ears::Got;
        match got {
            Got::Words(Some(text)) if !text.trim().is_empty() => {
                let text = text.trim().to_string();
                self.stage(id, |t| t.stage = Stage::Heard { text: text.clone() });
                Listened::Said { text, take: Some(id.into()) }
            }
            Got::Words(_) if spoke => {
                self.stage(id, |t| t.stage = Stage::Unheard { why: Unheard::NoWords });
                Listened::Unheard { take: id.into(), why: Unheard::NoWords }
            }
            Got::Words(_) => {
                self.delete(id);
                Listened::Nothing
            }
            Got::Failed(why) => {
                self.stage(id, |t| t.stage = Stage::Unheard { why: why.clone() });
                Listened::Unheard { take: id.into(), why }
            }
        }
    }

    /// Its words are going into an outbox, under its id.
    pub(crate) fn sent(&self, id: &str) {
        self.stage(id, |t| {
            if let Stage::Heard { text } | Stage::Unsent { text } | Stage::Sent { text } = &t.stage {
                t.stage = Stage::Sent { text: text.clone() };
            }
        });
    }
    /// Its words were heard and could not be put in any outbox.
    pub(crate) fn unsent(&self, id: &str) {
        self.stage(id, |t| {
            if let Stage::Heard { text } | Stage::Sent { text } = &t.stage {
                t.stage = Stage::Unsent { text: text.clone() };
            }
        });
    }
    /// His computer took the message made from it: the one fact on which its sound is deleted.
    pub(crate) fn taken(&self, id: &str) {
        self.came_of(id, Settled::Taken);
    }
    /// His computer took the message made from it, and what came of it: its sound is deleted, as for any taken.
    /// What came last is what stands: an answer told after "taken" says more.
    pub(crate) fn came_of(&self, id: &str, how: Settled) {
        // before the take is deleted: a wait that finds neither takes his words for not on their way
        self.note_settled(id, how);
        self.delete(id);
    }
    fn note_settled(&self, id: &str, how: Settled) {
        let (list, moved) = &self.settled;
        let mut list = list.lock().unwrap_or_else(|e| e.into_inner());
        match list.iter_mut().find(|(t, _)| t == id) {
            Some((_, was)) if how != Settled::Taken => *was = how,
            Some(_) => {}
            None => {
                list.push_back((id.to_string(), how));
                if list.len() > 16 {
                    list.pop_front();
                }
            }
        }
        moved.notify_all();
    }
    /// Wait until his computer has taken the take `id`, for no longer than `longest` and only while `go_on`
    /// says so: what came of it once it has; nothing when it was not on its way (he took it back, or it could
    /// go nowhere) or the wait ran out. Taken with no answer yet, it waits a moment more for one, which may
    /// ask him who it is for.
    pub(crate) fn wait_settled(&self, id: &str, longest: std::time::Duration, go_on: &dyn Fn() -> bool) -> Option<Settled> {
        let (list, moved) = &self.settled;
        let until = std::time::Instant::now() + longest;
        let mut seen = list.lock().unwrap_or_else(|e| e.into_inner());
        let mut taken_until: Option<std::time::Instant> = None;
        loop {
            let how = seen.iter().find(|(t, _)| t == id).map(|(_, how)| how.clone());
            let now = std::time::Instant::now();
            match how {
                Some(how @ (Settled::Asked { .. } | Settled::Answered { .. })) => return Some(how),
                Some(Settled::Taken) => {
                    let by = *taken_until.get_or_insert(now + ANSWER_WAIT);
                    if now >= by || now >= until || !go_on() {
                        return Some(Settled::Taken);
                    }
                }
                None => {
                    // only words on their way to his computer are waited for
                    let on_its_way = self.get(id).is_some_and(|t| matches!(t.stage, Stage::Sent { .. } | Stage::Heard { .. }));
                    if !on_its_way || now >= until || !go_on() {
                        return None;
                    }
                }
            }
            let end = taken_until.map_or(until, |t| t.min(until));
            seen = moved.wait_timeout(seen, end.saturating_duration_since(now).min(std::time::Duration::from_millis(250))).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
    /// He let go of what he is saying now, when a call opened the microphone for his reply: when it closes,
    /// nothing is sent and its sound is deleted. What was already said and is being heard or sent is not his
    /// to take back here.
    pub(crate) fn let_go_of_recording(&self) {
        let recording: Vec<String> = self.all().into_iter().filter(|t| t.stage == Stage::Recording).map(|t| t.id).collect();
        self.let_go.lock().unwrap_or_else(|e| e.into_inner()).extend(recording);
    }
    /// He let go of the take `id`, whatever it has got to short of his computer having it. Still being
    /// recorded or heard: when the listening ends nothing comes of it and its sound is deleted. Heard already:
    /// its record and sound are deleted now, and true is returned, so that whoever holds its words to send
    /// takes them back.
    pub(crate) fn let_go_of(&self, id: &str) -> bool {
        {
            // under the mark's lock: the end of the listening ([`Takes::ended_as`]) reads the mark and moves the
            // take on under it, so the take is either marked before it is heard or seen here as heard
            let mut let_go = self.let_go.lock().unwrap_or_else(|e| e.into_inner());
            match self.get(id).map(|t| t.stage) {
                None => return false,
                Some(Stage::Recording) => {
                    let_go.insert(id.to_string());
                    return false;
                }
                Some(_) => {}
            }
        }
        self.delete(id);
        true
    }
    /// Where the words of take `id` go now, while it is there.
    pub(crate) fn aim(&self, id: &str) -> Option<Aim> {
        self.get(id).map(|t| t.aim)
    }
    /// He picked someone else while he was still talking: take `id` goes to them, kept so for when it goes later.
    pub(crate) fn aim_at(&self, id: &str, aim: Aim) {
        self.stage(id, |t| t.aim = aim);
    }
    /// Is there still a take `id`? Once he let it go, or his computer took it, there is not.
    pub(crate) fn has(&self, id: &str) -> bool {
        self.get(id).is_some()
    }
    /// He let it go.
    pub(crate) fn discard(&self, id: &str) {
        self.delete(id);
    }
    /// Gone for good: the sound first, then the record, so a record may outlive its sound and never the
    /// other way round. (Made the other way: the record first, then its sound, [`Takes::begin`].)
    fn delete(&self, id: &str) {
        if self.get(id).is_none() {
            return;
        }
        if let Some(path) = self.path(id) {
            airband_io::files::remove(&path).ok();
        }
        self.change(|l| l.takes.retain(|t| t.id != id));
    }

    /// He asked for it to be tried again. `waiting`: an outbox has its words now.
    pub(crate) fn again(&self, id: &str, waiting: bool) -> Again {
        self.change(|l| {
            let Some(t) = l.takes.iter_mut().find(|t| t.id == id) else { return Again::Nothing };
            match &t.stage {
                Stage::Unheard { why } => {
                    t.stage = Stage::Hearing { was: why.clone() };
                    Again::Hear { aim: t.aim.clone() }
                }
                Stage::Unsent { text } => Again::Send { text: text.clone(), aim: t.aim.clone() },
                // its outbox was let go of (he unpaired that computer): it goes again as heard
                Stage::Sent { text } if !waiting => Again::Send { text: text.clone(), aim: t.aim.clone() },
                Stage::Recording | Stage::Hearing { .. } | Stage::Heard { .. } | Stage::Sent { .. } => Again::Nothing,
            }
        })
    }

    /// The recording of a take being heard again; nothing when it cannot be read, and it is back as it was.
    /// Whether he spoke in it is looked at again from the whole recording: a take the app closed on, or one
    /// found with no take, was never looked at to the end. One longer than a take can be is never read.
    pub(crate) fn replay(&self, id: &str) -> Option<Vec<u8>> {
        let sound = self.clip(id).and(self.path(id)).and_then(|p| airband_io::files::read_bytes(&p).ok().flatten());
        match &sound {
            None => self.back(id),
            Some(pcm) if spoken(pcm) => self.stage(id, |t| t.spoke = true),
            Some(_) => {}
        }
        sound
    }
    /// A take that was to be heard again and could not be: unheard as before.
    pub(crate) fn back(&self, id: &str) {
        self.stage(id, |t| {
            if let Stage::Hearing { was } = &t.stage {
                t.stage = Stage::Unheard { why: was.clone() };
            }
        });
    }
    /// What hearing it again made of it.
    pub(crate) fn heard_again(&self, id: &str, got: crate::ears::Got) -> Listened {
        let Some(spoke) = self.get(id).map(|t| t.spoke) else { return Listened::Nothing };
        self.settle(id, got, spoke)
    }

    /// The recording, as a WAV file to play.
    pub(crate) fn sound(&self, id: &str) -> Option<Vec<u8>> {
        self.clip(id)?;
        let pcm = self.path(id).and_then(|p| airband_io::files::read_bytes(&p).ok().flatten())?;
        let mut wav = crate::hears::wav_header(crate::ears::RATE, Some(pcm.len() as u32));
        wav.extend_from_slice(&pcm);
        Some(wav)
    }

    /// How long the recording is, in bytes of its sound (16-bit mono at [`crate::ears::RATE`]), to be played a
    /// part at a time ([`Takes::part`]) and never read whole. Nothing when it is no longer kept, cannot be read,
    /// or is longer than a take can be ([`could_be_a_take`]).
    pub(crate) fn clip(&self, id: &str) -> Option<u64> {
        self.get(id)?;
        let bytes = airband_io::files::metadata(&self.path(id)?).ok()?.len();
        could_be_a_take(bytes).then_some(bytes)
    }

    /// Up to `length` bytes of the recording's sound from `from` (at most [`PART_MOST`]), on a whole sample:
    /// empty past its end. Nothing when it is not kept, or cannot be read.
    pub(crate) fn part(&self, id: &str, from: u64, length: u32) -> Option<Vec<u8>> {
        self.get(id)?;
        let mut part = airband_io::files::read_part(&self.path(id)?, from, u64::from(length.min(PART_MOST) & !1)).ok()?;
        part.truncate(part.len() & !1);
        Some(part)
    }
}

/// Are more kept than [`KEEP`]?
fn over(l: &List) -> bool {
    l.takes.len() > KEEP.takes || l.takes.iter().map(|t| t.bytes).sum::<u64>() > KEEP.bytes
}

/// Did he speak anywhere in this sound?
fn spoken(pcm: &[u8]) -> bool {
    let mut end = Endpointer::new(crate::ears::RATE);
    samples(pcm).chunks(320).any(|frame| {
        end.feed(frame);
        end.speaking
    })
}

/// What was left partway when the app last closed: a take still recording or being heard is unheard, one heard
/// and not yet in an outbox is unsent. A take whose sound is gone was deleted and its record not yet: it goes,
/// unless the record holds words heard and not yet in an outbox, which are his and kept. Sound with no take
/// (its list was set aside, or lost) is kept as a take not heard. A folder that cannot be read is left as it is.
fn recover(list: &mut List, folder: &Path) {
    let path = |id: &str| folder.join(format!("{id}.pcm"));
    list.takes.retain_mut(|t| {
        match airband_io::files::metadata(&path(&t.id)) {
            Ok(m) => t.bytes = m.len(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                t.bytes = 0;
                if !matches!(t.stage, Stage::Heard { .. } | Stage::Unsent { .. }) {
                    return false;
                }
            }
            Err(_) => {}
        }
        t.stage = match std::mem::replace(&mut t.stage, Stage::Recording) {
            Stage::Recording => Stage::Unheard { why: Unheard::Interrupted },
            Stage::Hearing { was } => Stage::Unheard { why: was },
            Stage::Heard { text } => Stage::Unsent { text },
            other => other,
        };
        true
    });
    let Ok(files) = airband_io::files::entries(folder) else { return };
    let strays: Vec<PathBuf> = files.into_iter().filter(|f| !list.takes.iter().any(|t| path(&t.id) == *f)).collect();
    for file in &strays {
        // the folder holds only sound, each file named by its take's id
        let Some(id) = file.file_stem().and_then(|s| s.to_str()).filter(|id| path(id) == **file) else { continue };
        let Ok(m) = airband_io::files::metadata(file) else { continue };
        if m.len() == 0 {
            // begun, with nothing recorded in it
            airband_io::files::remove(file).ok();
            continue;
        }
        let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or_else(now_ms, |d| d.as_millis() as u64);
        list.takes.push(Take { id: id.to_string(), at, aim: Aim::default(), stage: Stage::Unheard { why: Unheard::Interrupted }, spoke: false, bytes: m.len() });
    }
    list.takes.sort_by_key(|t| t.at);
}

/// One take's sound on its way to the phone, as it is captured.
pub(crate) struct Recorder {
    pub(crate) id: String,
    file: Option<std::fs::File>,
    end: Endpointer,
    spoke: bool,
    /// He talked and stopped, or never started: what a reply opened for him (not by his own tap) ends on.
    finished: bool,
    /// The host stopped the microphone.
    ended: bool,
    bytes: u64,
    /// Bytes written since the file was last flushed to the disk.
    unflushed: u64,
    /// The kind of device it is recorded on, for what he is told when it could not be kept.
    on: crate::engines::DeviceKind,
}

impl Recorder {
    /// Keep this piece: on the disk before the next is read. The words to tell him when it could not be.
    fn keep(&mut self, bytes: &[u8]) -> Option<String> {
        for frame in samples(bytes).chunks(320) {
            if matches!(self.end.feed(frame), Speech::Finished | Speech::Silence) {
                self.finished = true;
            }
        }
        self.spoke |= self.end.speaking;
        self.bytes += bytes.len() as u64;
        self.unflushed += bytes.len() as u64;
        let file = self.file.as_mut()?;
        let flush = self.unflushed >= FLUSH_EVERY;
        match file.write_all(bytes).and_then(|()| if flush { file.sync_data() } else { Ok(()) }) {
            Ok(()) => {
                if flush {
                    self.unflushed = 0;
                }
                None
            }
            Err(e) => {
                // told once: the rest of this take is not kept
                self.file = None;
                Some(crate::kept::not_kept_io(&e, self.on))
            }
        }
    }
    /// What is written and not yet flushed goes to the disk: the take has ended.
    fn flush(&mut self) {
        if let Some(file) = self.file.as_mut() {
            file.sync_data().ok();
        }
        self.unflushed = 0;
    }
}

/// What he says, from the microphone into a take: each piece is written to the take as it is read, by a reader
/// of its own ([`Capture::record`]), and held for whatever listens until it takes it. What listens may come
/// late, or not at all (the connection it was handed to was replaced first): the sound is on the phone all the
/// same, from its first sample to its last.
pub(crate) struct Capture {
    /// The take it is written to.
    pub(crate) id: String,
    /// Where his words go, as he aimed them when the microphone opened. He may aim them elsewhere while he
    /// talks ([`Takes::aim_at`]): what goes reads its take's.
    pub(crate) aim: Aim,
    held: Mutex<Held>,
    moved: std::sync::Condvar,
    /// The host's microphone was stopped: once, by whichever came first, his end or the listening's.
    stopped: AtomicBool,
}

/// What a capture holds between the microphone and whatever listens.
struct Held {
    /// Whether the host's microphone opened; nothing until it has been asked.
    opened: Option<bool>,
    /// Read from the microphone and written to the take, and not yet taken by what listens.
    waiting: VecDeque<Vec<u8>>,
    /// Something listening has begun to take it.
    taken: bool,
    /// The take's file. Its `ended` says the microphone gave its last and all of it is on the phone.
    rec: Recorder,
}

impl Takes {
    /// He has started talking: a new take, ready to be written from the microphone's first sample.
    pub(crate) fn capture(&self, aim: Aim) -> Capture {
        let rec = self.begin(aim.clone());
        let id = rec.id.clone();
        Capture { id, aim, held: Mutex::new(Held { opened: None, waiting: VecDeque::new(), taken: false, rec }), moved: std::sync::Condvar::new(), stopped: AtomicBool::new(false) }
    }
}

impl Capture {
    fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Open the host's microphone `mic` and write everything read from it to the take, until it gives its
    /// last. Blocks until then: run it on a thread of its own.
    pub(crate) fn record(&self, takes: &Takes, mic: &dyn Microphone) {
        let opened = mic.record_start(crate::ears::RATE);
        self.held().opened = Some(opened);
        self.moved.notify_all();
        // a microphone that did not open gives nothing
        if opened {
            loop {
                let bytes = mic.record_read();
                if bytes.is_empty() {
                    break;
                }
                let told = {
                    let mut held = self.held();
                    let told = held.rec.keep(&bytes);
                    held.waiting.push_back(bytes);
                    told
                };
                self.moved.notify_all();
                if let Some(told) = told {
                    takes.say(told);
                }
            }
        }
        // all he said is off the microphone, and on the phone
        self.stop(mic);
        {
            let mut held = self.held();
            held.rec.flush();
            held.rec.ended = true;
        }
        self.moved.notify_all();
    }
    /// Stop the host's microphone, once.
    fn stop(&self, mic: &dyn Microphone) {
        if !self.stopped.swap(true, Ordering::SeqCst) {
            mic.record_stop();
        }
    }
    /// Wait until `until` holds of what is held.
    fn wait(&self, until: impl Fn(&Held) -> bool) -> std::sync::MutexGuard<'_, Held> {
        let mut held = self.held();
        while !until(&held) {
            held = self.moved.wait(held).unwrap_or_else(|e| e.into_inner());
        }
        held
    }
    /// Has anything listening begun to take it?
    pub(crate) fn taken(&self) -> bool {
        self.held().taken
    }
    /// What listens reads it through this; `mic` is the host's microphone, stopped from here when the
    /// listening ends first.
    pub(crate) fn tape<'a>(&'a self, mic: &'a dyn Microphone) -> Tape<'a> {
        Tape { capture: self, mic }
    }
    /// Once all of it is on the phone: what the listening made of it, kept with the take ([`Takes::ended`]).
    pub(crate) fn ended(&self, takes: &Takes, got: crate::ears::Got) -> Listened {
        let held = self.wait(|h| h.rec.ended);
        let (id, spoke, bytes) = (held.rec.id.clone(), held.rec.spoke, held.rec.bytes);
        drop(held);
        takes.ended_as(&id, spoke, bytes, got)
    }
}

/// The host's microphone as whatever listens reads it: what [`Capture::record`] wrote to the take, in the
/// order it was read, so the recording is whole whether or not the listening goes well.
pub(crate) struct Tape<'a> {
    capture: &'a Capture,
    mic: &'a dyn Microphone,
}

impl Tape<'_> {
    /// The listening stopped before he did: wait for the rest, so all he said is kept. To the end is until the
    /// host stops the microphone when he opened it himself (`manual`), and otherwise until he stops talking.
    pub(crate) fn rest(&self, manual: bool) {
        drop(self.capture.wait(|h| h.rec.ended || (!manual && h.rec.finished)));
    }
    /// The host's microphone gave its last, or was stopped from here: nothing more is recorded.
    pub(crate) fn ended(&self) -> bool {
        self.capture.stopped.load(Ordering::SeqCst) || self.capture.held().rec.ended
    }
}

impl Microphone for Tape<'_> {
    /// Whether the host's microphone opened, once it has been asked.
    fn record_start(&self, _: u32) -> bool {
        let mut held = self.capture.wait(|h| h.opened.is_some());
        held.taken = true;
        held.opened == Some(true)
    }
    fn record_read(&self) -> Vec<u8> {
        let mut held = self.capture.wait(|h| h.rec.ended || !h.waiting.is_empty());
        held.taken = true;
        held.waiting.pop_front().unwrap_or_default()
    }
    fn record_stop(&self) {
        self.capture.stop(self.mic);
    }
}

/// A recording played in place of the microphone, for hearing a take again: a second at a time. `paced`, for a
/// live service: no faster than it was spoken, as the service was made to be given it, so it keeps up and ends
/// its turn on the whole of it. Otherwise as fast as it is read.
pub(crate) struct Replay<'a> {
    host: &'a dyn RadioHost,
    left: Mutex<VecDeque<Vec<u8>>>,
    /// When the first second was given, for a paced one, and how many have been.
    paced: Option<Mutex<(Option<std::time::Instant>, u32)>>,
}

impl<'a> Replay<'a> {
    pub(crate) fn of(host: &'a dyn RadioHost, pcm: &[u8], paced: bool) -> Replay<'a> {
        Replay { host, left: Mutex::new(pcm.chunks(crate::ears::RATE as usize * 2).map(<[u8]>::to_vec).collect()), paced: paced.then(|| Mutex::new((None, 0))) }
    }
}

impl Microphone for Replay<'_> {
    fn record_start(&self, _: u32) -> bool {
        true
    }
    fn record_read(&self) -> Vec<u8> {
        if let Some(paced) = &self.paced {
            let mut paced = paced.lock().unwrap_or_else(|e| e.into_inner());
            let began = *paced.0.get_or_insert_with(std::time::Instant::now);
            // the next second is due once as much time has gone by as has been given
            thread::sleep((began + Duration::from_secs(paced.1.into())).saturating_duration_since(std::time::Instant::now()));
            paced.1 += 1;
        }
        self.left.lock().unwrap_or_else(|e| e.into_inner()).pop_front().unwrap_or_default()
    }
}
impl Speaker for Replay<'_> {
    fn play(&self, rate: u32, pcm: Vec<u8>, last: bool) -> Option<String> {
        self.host.play(rate, pcm, last)
    }
    fn words(&self, text: String, starts: Vec<u32>, at_ms: Vec<u32>) {
        self.host.words(text, starts, at_ms);
    }
}
impl Screen for Replay<'_> {
    // not the microphone and not a call: nothing for a call screen, and nothing to show as he speaks
    fn status(&self, _: RadioStatus) {}
    fn hearing(&self, _: String) {}
    fn outbox(&self, waiting: Vec<Outgoing>, note: Option<crate::Note>) {
        self.host.outbox(waiting, note);
    }
    fn landed(&self, messages: Vec<Outgoing>) {
        self.host.landed(messages);
    }
    fn told(&self, text: String) {
        self.host.told(text);
    }
    fn unplaced(&self, message: Outgoing, elsewhere: Option<String>, ask: Vec<String>) {
        self.host.unplaced(message, elsewhere, ask);
    }
}
impl Engine for Replay<'_> {
    fn run_model(&self, engine: String, folder: String, job: ChoiceJob, input: Vec<u8>) -> Option<Vec<u8>> {
        self.host.run_model(engine, folder, job, input)
    }
}
impl Typed for Replay<'_> {
    fn speak(&self, text: String) {
        self.host.speak(text);
    }
}

#[cfg(test)]
pub(crate) mod tests;
