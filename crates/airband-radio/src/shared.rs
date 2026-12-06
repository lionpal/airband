//! What the app and its notification extension both keep that is no secret, in the folder they share (an iPhone
//! App Group's container): each team's colour, the sets of buttons a notification can carry, what became
//! of the latest notifications (for the connection record), what the latest ones said (for the chat, before
//! the computer is asked), what the tile shows ([`crate::tile`]), and how many agents wait on him on each
//! computer (the icon badge). Keys and pairing links stay where the host
//! keeps secrets.
//!
//! Two processes write here. Each kind is changed under a lock on a file beside it, held across processes, so
//! one never writes over what the other has just kept. The two can be different builds while the app is updated:
//! each file is kept in the one envelope (`airband_io::kept::Keepable`), and one a newer build kept is never
//! written over by an older one. What an older build reads in its place is said where it is read.
use airband_core::schema::{Speaks, Versioned};
use airband_io::kept::{Keepable, Keeper, Loaded};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// How many sets of answer buttons are kept, newest first. A question older than these shows its reply box and
/// no answers.
pub const KEPT_ANSWER_SETS: usize = 32;

/// The files kept in the shared folder.
const ANSWER_SETS: &str = "answer-sets.json";
const NOTICES: &str = "notices.json";
const ARRIVED: &str = "arrived.json";
const TILE: &str = "tile.json";
const COLOURS: &str = "team-colours.json";
const ASKING: &str = "asking.json";

/// The shared folder.
#[derive(uniffi::Object)]
pub struct SharedFolder {
    dir: PathBuf,
}

impl SharedFolder {
    fn at(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
    fn locked(&self, name: &str) -> Option<airband_io::files::Lock> {
        airband_io::files::lock(&self.at(name)).map_err(|e| crate::log::line(format_args!("the lock {name} in the shared folder cannot be taken: {e}"))).ok()
    }
    /// What is kept in the file `name`, as it is now, and the keeper that saves it again. Nothing when a newer
    /// build kept it: what it holds is not known here, and every save to it is refused. What could not be read
    /// is said, and is the default, as for every kept file.
    fn now<T: Keepable + Default>(&self, name: &str) -> (Option<T>, Keeper) {
        let (kept, keeper, loaded) = Keeper::open::<T>(Some(self.at(name)));
        if let Some(trouble) = loaded.trouble() {
            crate::log::line(trouble);
        }
        (if matches!(loaded, Loaded::Newer { .. }) { None } else { Some(kept) }, keeper)
    }
    /// Changes the counts of agents waiting on him, under their lock: the count over all his computers, once
    /// kept. Nothing when it could not be, or a newer build keeps them.
    fn change_asking(&self, change: impl FnOnce(&mut Asking)) -> Option<u32> {
        let _held = self.locked("asking.lock")?;
        let (Some(mut kept), keeper) = self.now::<Asking>(ASKING) else { return None };
        let before = kept.computers.clone();
        change(&mut kept);
        if kept.computers != before {
            keeper.save(&kept).into_result().map_err(crate::log::line).ok()?;
        }
        Some(kept.computers.values().fold(0u32, |all, n| all.saturating_add(*n)))
    }
    /// Changes what the tile holds, under its lock. Whether what it shows changed; false when it could not be
    /// kept.
    fn change_tile(&self, change: impl FnOnce(&crate::tile::TileKept) -> crate::tile::TileKept) -> bool {
        let Some(_held) = self.locked("tile.lock") else { return false };
        // a newer build's tile is left to it
        let (Some(kept), keeper) = self.now::<crate::tile::TileKept>(TILE) else { return false };
        let now = change(&kept);
        if now == kept {
            return false;
        }
        keeper.save(&now).into_result().map_err(crate::log::line).is_ok() && now.shows != kept.shows
    }
}

#[uniffi::export]
impl SharedFolder {
    /// The folder at `dir`, which the host has made.
    #[uniffi::constructor]
    pub fn new(dir: String) -> Arc<SharedFolder> {
        Arc::new(SharedFolder { dir: PathBuf::from(dir) })
    }

    /// Each team's colour as last kept: none for a team not in it. None at all when a newer build kept them:
    /// a notification is then shown without its team's colour.
    pub fn colours(&self) -> HashMap<String, u8> {
        self.now::<TeamColours>(COLOURS).0.unwrap_or_default().colours
    }

    /// Keep each team's colour as [`crate::DeskView::colours`] gives it. False when it was not kept.
    pub fn keep_colours(&self, colours: HashMap<String, u8>) -> bool {
        let Some(_held) = self.locked("team-colours.lock") else { return false };
        let (_, keeper) = self.now::<TeamColours>(COLOURS);
        keeper.save(&TeamColours { colours }).into_result().map_err(crate::log::line).is_ok()
    }

    /// Add a question's answers to the sets of buttons kept, newest first, under the lock, which is let go
    /// before this returns: the host then registers what it gives with its system, holding nothing, and once
    /// its system has them reads [`SharedFolder::answer_sets_rev`]. A different number means another process
    /// kept a change meanwhile and may have registered before this one: the host registers the sets again, as
    /// they are now. With no answers, the sets as they are (the app registers them with its fixed ones when it
    /// starts). None when the lock cannot be taken or the sets cannot be kept: nothing is registered then.
    pub fn answer_sets(&self, adding: Option<Vec<String>>) -> Option<AnswerSets> {
        let _held = self.locked("answer-sets.lock")?;
        // a newer build's sets are not known here: nothing is registered from them, and they are not written over
        let (Some(kept), keeper) = self.now::<AnswerSets>(ANSWER_SETS) else { return None };
        match adding {
            Some(options) => {
                let sets = AnswerSets { rev: kept.rev + 1, sets: newest_first(kept.sets, options) };
                keeper.save(&sets).into_result().map_err(crate::log::line).ok()?;
                Some(sets)
            }
            None => Some(kept),
        }
    }

    /// Keep what became of a notification, newest last, no more than [`KEPT_NOTICES`]. False when it was not kept.
    pub fn keep_notice(&self, shown: NoticeShown) -> bool {
        let Some(_held) = self.locked("notices.lock") else { return false };
        let (Some(mut kept), keeper) = self.now::<Notices>(NOTICES) else { return false };
        kept.notices.push(shown);
        let extra = kept.notices.len().saturating_sub(KEPT_NOTICES);
        kept.notices.drain(..extra);
        keeper.save(&kept).into_result().map_err(crate::log::line).is_ok()
    }

    /// Keep what a notification just opened ([`crate::open_notice`]) says, for the app to show in the chat the
    /// moment it opens ([`crate::Desk::arrived`]): newest last, no more than [`KEPT_ARRIVED`], a message once, in
    /// its newest words. What an older computer sends when a line stops being news lets that message's go. False
    /// when it was not kept.
    pub fn keep_arrived(&self, opening: crate::NoticeOpening, at: u64) -> bool {
        let Some(_held) = self.locked("arrived.lock") else { return false };
        let (Some(mut kept), keeper) = self.now::<ArrivedFile>(ARRIVED) else { return false };
        let arrived = &mut kept.arrived;
        match opening {
            crate::NoticeOpening::Opened { notice: n } => {
                arrived.retain(|a| a.message != n.message);
                arrived.push(Arrived { station: n.station, message: n.message, rev: n.rev, from: n.title, words: n.body, room: n.room, agent: n.agent, at });
                let extra = arrived.len().saturating_sub(KEPT_ARRIVED);
                arrived.drain(..extra);
            }
            crate::NoticeOpening::Withdrawn { message, .. } => arrived.retain(|a| a.message != message),
            crate::NoticeOpening::Counted { .. } | crate::NoticeOpening::Plain { .. } => return true,
        }
        keeper.save(&kept).into_result().map_err(crate::log::line).is_ok()
    }

    /// Keep how many agents wait on him on the computer a notification just opened ([`crate::open_notice`])
    /// came from, as it says. The icon badge to show: the count over all his computers, each as last said.
    /// Nothing when the notification says no count (its computer's airband is older), or when it could not be
    /// kept: the badge is then left as it is.
    pub fn keep_asking_heard(&self, opening: crate::NoticeOpening) -> Option<u32> {
        let (computer, asking) = match opening {
            crate::NoticeOpening::Opened { notice } => (notice.station, notice.asking?),
            crate::NoticeOpening::Withdrawn { asking, .. } => asking.map(|a| (a.computer, a.asking))?,
            crate::NoticeOpening::Counted { asking } => (asking.computer, asking.asking),
            crate::NoticeOpening::Plain { .. } => return None,
        };
        self.change_asking(|kept| {
            kept.computers.insert(computer, asking);
        })
    }

    /// Keep how many agents wait on him on each computer the desk has heard from ([`crate::DeskView::waiting_on_you`]),
    /// and let go of any computer not in `paired` (each by its [`crate::DeskComputer::id`]). A paired computer
    /// not heard from yet keeps the count last kept for it. The icon badge to show: the count over all his
    /// computers. Nothing when it could not be kept: the badge is then left as it is.
    pub fn keep_asking(&self, heard: HashMap<String, u32>, paired: Vec<String>) -> Option<u32> {
        self.change_asking(|kept| {
            kept.computers.retain(|computer, _| paired.contains(computer));
            kept.computers.extend(heard.into_iter().filter(|(computer, _)| paired.contains(computer)));
        })
    }

    /// What the latest notifications said, oldest first. None when a newer build kept them: the chat waits for
    /// the computer's own.
    pub fn arrived(&self) -> Vec<Arrived> {
        self.now::<ArrivedFile>(ARRIVED).0.unwrap_or_default().arrived
    }

    /// What became of the latest notifications, oldest first. None when a newer build kept them: the connection
    /// record goes without.
    pub fn notices(&self) -> Vec<NoticeShown> {
        self.now::<Notices>(NOTICES).0.unwrap_or_default().notices
    }

    /// The same, as lines for the connection record.
    pub fn notice_lines(&self) -> Vec<String> {
        self.notices().iter().map(NoticeShown::line).collect()
    }

    /// Keep what the app has from the chat for the tile ([`crate::Desk::tile`]), in place of what was kept, but
    /// for lines an older computer has said stopped being news since. True when what the tile shows changed: the
    /// host asks for it to be drawn again.
    pub fn keep_tile(&self, facts: crate::TileFacts) -> bool {
        self.change_tile(|kept| kept.with_chat(facts))
    }

    /// What a notification just opened ([`crate::open_notice`]) changes on the tile: a question or news put on,
    /// or a line that stopped being news taken off. True when what the tile shows changed.
    pub fn tile_heard(&self, opening: crate::NoticeOpening) -> bool {
        self.change_tile(|kept| kept.heard(&opening))
    }

    /// What the tile shows, as last kept. Nothing going on when a newer build kept it: what that build kept is
    /// for it to show.
    pub fn tile(&self) -> crate::TileView {
        self.now::<crate::tile::TileKept>(TILE).0.unwrap_or_default().shows
    }

    /// Where the tile's file is: the host gives it the protection it needs, and the tile reads it.
    pub fn tile_path(&self) -> String {
        self.at(TILE).display().to_string()
    }

    /// The number of the change last kept to the answer sets. None when they cannot be read, or a newer build
    /// kept them.
    pub fn answer_sets_rev(&self) -> Option<u64> {
        let _held = self.locked("answer-sets.lock")?;
        Some(self.now::<AnswerSets>(ANSWER_SETS).0?.rev)
    }
}

/// `options` first, the rest after in the order they were kept, the same set never twice, and no more than
/// [`KEPT_ANSWER_SETS`].
fn newest_first(kept: Vec<Vec<String>>, options: Vec<String>) -> Vec<Vec<String>> {
    let mut sets: Vec<Vec<String>> = kept.into_iter().filter(|s| *s != options).collect();
    sets.insert(0, options);
    sets.truncate(KEPT_ANSWER_SETS);
    sets
}

/// How many notifications' outcomes are kept.
pub const KEPT_NOTICES: usize = 20;

/// How many notifications' words are kept for the chat.
pub const KEPT_ARRIVED: usize = 20;

/// What one notification said, as the phone opened it: the chat shows it in these words from the moment the app
/// opens until the computer's own chat has the message ([`crate::Desk::arrived`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct Arrived {
    /// The computer it came from, as [`crate::OpenedNotice::station`].
    pub station: String,
    /// The message it is about.
    pub message: String,
    /// The message's change count when it was sent.
    pub rev: u64,
    /// Who it is from and what it says, as the notification showed them.
    pub from: String,
    pub words: String,
    /// Its team's room and its agent, either empty when it had none.
    pub room: String,
    pub agent: String,
    /// When it arrived, in milliseconds since 1970.
    pub at: u64,
}

/// What the phone did with one notification: when, and what it showed. No words of it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct NoticeShown {
    /// Milliseconds since 1970.
    pub at: u64,
    pub how: NoticeHow,
}

/// How a notification was shown.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Enum)]
#[serde(rename_all = "kebab-case", tag = "how")]
pub enum NoticeHow {
    /// Opened and shown with its sender, its words and these buttons. `message` is the line's id.
    Opened { message: String, buttons: crate::NoticeButtonSet, permission: bool },
    /// The answers it offered could not be registered as buttons: shown with its reply box alone.
    AnswersNotRegistered { message: String },
    /// Not opened: shown in the push service's few words, for this reason.
    Plain { why: crate::NoticeTrouble },
    /// The system's time for opening it ran out first: shown in the push service's few words.
    OutOfTime,
    /// An older computer said `message` was no longer news, for this reason: nothing shown for it, and what
    /// was shown for `message` left where it was.
    Withdrawn { message: String, why: airband_core::radio::Withdrawn },
    /// Newer words for `message`, whose notification he had already put away: nothing shown.
    NotReplaced { message: String },
    /// A count of the agents waiting on him, alone: the icon badge set, nothing shown. Added in version 3.
    Counted,
}

impl NoticeShown {
    fn line(&self) -> String {
        let when = airband_core::clock::rfc3339(self.at);
        match &self.how {
            NoticeHow::Opened { message, buttons, permission } => {
                let what = if *permission { "request for leave" } else { "notification" };
                let with = match buttons {
                    crate::NoticeButtonSet::Permit => "Allow and Deny",
                    crate::NoticeButtonSet::PermitAfterReading => "Deny only (too long to allow unread)",
                    crate::NoticeButtonSet::Answers => "its answers",
                    crate::NoticeButtonSet::Reply => "a reply box",
                };
                format!("{when} {what} {message} shown with {with}")
            }
            NoticeHow::AnswersNotRegistered { message } => format!("{when} notification {message} shown with a reply box: its answers could not be made buttons"),
            NoticeHow::Plain { why } => format!("{when} a notification shown without its words: {why}"),
            // the phone's notification extension is given only so long; nothing else opens notifications
            NoticeHow::OutOfTime => format!("{when} a notification shown without its words: the phone ran out of time to open it"),
            NoticeHow::Withdrawn { message, why } => format!("{when} line {message} no longer news ({}); its notification left as it was", withdrawn(*why)),
            NoticeHow::NotReplaced { message } => format!("{when} notification {message} not shown again in its newer words: it had been put away"),
            NoticeHow::Counted => format!("{when} the count of agents waiting on you came; nothing shown"),
        }
    }
}

/// The sets of answer buttons, newest first, and the number of the change that kept them. `answer-sets.json`
/// (`airband.kept.answer-sets/1`; version 0, from before versions, has the same shape).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct AnswerSets {
    pub rev: u64,
    pub sets: Vec<Vec<String>>,
}
impl Versioned for AnswerSets {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.answer-sets", oldest: 0, newest: 1 };
}
impl Keepable for AnswerSets {}

/// `notices.json` (`airband.kept.notices/3`): what became of the latest notifications. Version 0, from before
/// versions, was the list alone; versions 1 and 2 are read as today's shape, as they knew no reason
/// [`crate::NoticeTrouble::NotChangeable`] (new in 2) and no [`NoticeHow::Counted`] (new in 3), which an older
/// build cannot read.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Notices {
    notices: Vec<NoticeShown>,
}
impl Versioned for Notices {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.notices", oldest: 0, newest: 3 };
}
impl Keepable for Notices {
    fn older(version: u32, kept: serde_json::Value) -> serde_json::Result<Self> {
        match version {
            0 => Ok(Notices { notices: serde_json::from_value(kept)? }),
            _ => serde_json::from_value(kept),
        }
    }
}

/// `arrived.json` (`airband.kept.arrived/1`): what the latest notifications said. Version 0, from before versions,
/// was the list alone.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct ArrivedFile {
    arrived: Vec<Arrived>,
}
impl Versioned for ArrivedFile {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.arrived", oldest: 0, newest: 1 };
}
impl Keepable for ArrivedFile {
    fn older(_: u32, kept: serde_json::Value) -> serde_json::Result<Self> {
        Ok(ArrivedFile { arrived: serde_json::from_value(kept)? })
    }
}

/// `team-colours.json` (`airband.kept.team-colours/1`): each team's colour, for a notification. Version 0, from
/// before versions, was the map alone.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct TeamColours {
    colours: HashMap<String, u8>,
}
impl Versioned for TeamColours {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.team-colours", oldest: 0, newest: 1 };
}
impl Keepable for TeamColours {
    fn older(_: u32, kept: serde_json::Value) -> serde_json::Result<Self> {
        Ok(TeamColours { colours: serde_json::from_value(kept)? })
    }
}

/// `asking.json` (`airband.kept.asking/1`): how many agents wait on him on each computer, by its
/// [`crate::DeskComputer::id`], as the desk or a notification from it last said. What the icon badge counts.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Asking {
    computers: HashMap<String, u32>,
}
impl Versioned for Asking {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.asking", oldest: 1, newest: 1 };
}
impl Keepable for Asking {}

/// Why a line stopped being news, as the connection record says it.
fn withdrawn(why: airband_core::radio::Withdrawn) -> &'static str {
    use airband_core::radio::{NotRead, Withdrawn};
    match why {
        Withdrawn::Heard => "you heard it read aloud",
        Withdrawn::Read => "you had it on screen on another device",
        Withdrawn::NotRead { reason } => match reason {
            NotRead::Routine => "nothing in it needed you",
            NotRead::Superseded => "its agent said something newer",
            NotRead::Answered => "you answered its agent, or it went back to work",
            NotRead::Dismissed => "you let the question go",
            NotRead::AgentGone => "its agent stopped running",
            NotRead::Stale => "it was old news when you turned reading aloud on",
            NotRead::PermissionEnded => "the request was over",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The folder, for a test.
    fn folder() -> (Arc<SharedFolder>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("airband-shared-{}", airband_core::encode::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        (SharedFolder::new(dir.display().to_string()), dir)
    }

    #[test]
    fn what_became_of_each_notification_is_kept_newest_last_and_only_so_many() {
        let (shared, dir) = folder();
        assert!(shared.notices().is_empty());
        let plain = NoticeShown { at: 1_000, how: NoticeHow::Plain { why: crate::NoticeTrouble::KeysUnreadable { status: -25308 } } };
        for n in 0..KEPT_NOTICES + 3 {
            assert!(shared.keep_notice(NoticeShown { at: n as u64, how: NoticeHow::Opened { message: format!("m{n}"), buttons: crate::NoticeButtonSet::Permit, permission: true } }));
        }
        assert!(shared.keep_notice(plain.clone()));
        let kept = shared.notices();
        assert_eq!(kept.len(), KEPT_NOTICES);
        assert_eq!(kept.last(), Some(&plain));
        let lines = shared.notice_lines();
        assert!(lines.last().unwrap().ends_with("shown without its words: the pairings could not be read (error -25308)"), "{lines:?}");
        assert!(lines[0].ends_with("request for leave m4 shown with Allow and Deny"), "{lines:?}");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A notification as the phone opened it.
    fn opened(message: &str, rev: u64, body: &str) -> crate::NoticeOpening {
        crate::NoticeOpening::Opened { notice: crate::OpenedNotice { station: "ch1".into(), message: message.into(), title: "shop 1".into(), subtitle: String::new(), body: body.into(), badge: "S1".into(), colour: None, room: "ch1/shop".into(), agent: "a1".into(), question: false, options: Vec::new(), permission: false, buttons: crate::NoticeButtonSet::Reply, thread: "ch1/a1".into(), level: crate::NoticeLevel::Active, tag: format!("t{message}"), rev, replacing: false, state: None, who_for: None, asking: None } }
    }

    #[test]
    fn what_each_notification_said_is_kept_for_the_chat_once_in_its_newest_words_until_it_is_taken_down() {
        let (shared, dir) = folder();
        assert!(shared.arrived().is_empty());
        for n in 0..KEPT_ARRIVED + 2 {
            assert!(shared.keep_arrived(opened(&format!("m{n}"), n as u64, "Done."), 1_000 + n as u64));
        }
        let kept = shared.arrived();
        assert_eq!(kept.len(), KEPT_ARRIVED);
        assert_eq!(kept[0].message, "m2");
        // newer words for one already kept: once, last, in those words
        assert!(shared.keep_arrived(opened("m5", 5, "Done, with the summary."), 9_000));
        let kept = shared.arrived();
        assert_eq!(kept.iter().filter(|a| a.message == "m5").count(), 1);
        let last = kept.last().unwrap();
        assert_eq!((last.message.as_str(), last.words.as_str(), last.from.as_str(), last.station.as_str(), last.room.as_str(), last.agent.as_str(), last.rev, last.at), ("m5", "Done, with the summary.", "shop 1", "ch1", "ch1/shop", "a1", 5, 9_000));
        // taken down: no longer news, so not shown
        assert!(shared.keep_arrived(crate::NoticeOpening::Withdrawn { message: "m5".into(), tag: "tm5".into(), why: airband_core::radio::Withdrawn::Heard, asking: None }, 9_500));
        assert!(!shared.arrived().iter().any(|a| a.message == "m5"));
        // one that could not be opened changes nothing
        assert!(shared.keep_arrived(crate::NoticeOpening::Plain { why: crate::NoticeTrouble::NotSealed }, 9_600));
        assert_eq!(shared.arrived().len(), KEPT_ARRIVED - 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn what_a_newer_build_kept_in_the_shared_folder_is_never_written_over_by_this_one() {
        let (shared, dir) = folder();
        let files = [("tile.json", "airband.kept.tile/2"), ("answer-sets.json", "airband.kept.answer-sets/2"), ("notices.json", "airband.kept.notices/4"), ("arrived.json", "airband.kept.arrived/2"), ("team-colours.json", "airband.kept.team-colours/2")];
        for (file, schema) in files {
            std::fs::write(dir.join(file), format!(r#"{{"schema":"{schema}","shape":"new"}}"#)).unwrap();
        }
        assert!(!shared.keep_tile(crate::TileFacts::default()));
        assert!(!shared.tile_heard(opened("m1", 1, "Hi.")));
        assert_eq!(shared.answer_sets(Some(vec!["Yes".into()])), None);
        assert_eq!(shared.answer_sets(None), None);
        assert_eq!(shared.answer_sets_rev(), None);
        assert!(!shared.keep_notice(NoticeShown { at: 1, how: NoticeHow::OutOfTime }));
        assert!(!shared.keep_arrived(opened("m1", 1, "Hi."), 1));
        assert!(!shared.keep_colours(HashMap::from([("shop".to_string(), 1)])));
        let left: Vec<String> = files.iter().map(|(f, _)| std::fs::read_to_string(dir.join(f)).unwrap()).collect();
        let _ = std::fs::remove_dir_all(&dir);
        for ((file, schema), left) in files.iter().zip(left) {
            assert_eq!(left, format!(r#"{{"schema":"{schema}","shape":"new"}}"#), "{file}");
        }
    }

    #[test]
    fn what_a_build_from_before_versions_kept_in_the_shared_folder_reads_as_it_is() {
        let (shared, dir) = folder();
        std::fs::write(dir.join("team-colours.json"), br#"{"shop":2}"#).unwrap();
        std::fs::write(dir.join("notices.json"), br#"[{"at":5,"how":{"how":"out-of-time"}}]"#).unwrap();
        std::fs::write(dir.join("answer-sets.json"), br#"{"rev":3,"sets":[["Yes","No"]]}"#).unwrap();
        let (colours, notices, sets) = (shared.colours(), shared.notices(), shared.answer_sets(None));
        assert!(shared.keep_notice(NoticeShown { at: 6, how: NoticeHow::OutOfTime }));
        let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("notices.json")).unwrap()).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(colours, HashMap::from([("shop".to_string(), 2)]));
        assert_eq!(notices, [NoticeShown { at: 5, how: NoticeHow::OutOfTime }]);
        assert_eq!(sets, Some(AnswerSets { rev: 3, sets: vec![vec!["Yes".into(), "No".into()]] }));
        assert_eq!((kept["schema"].as_str(), kept["notices"].as_array().map(Vec::len)), (Some("airband.kept.notices/3"), Some(2)));
    }

    #[test]
    fn notices_kept_as_version_one_read_as_they_are_and_are_kept_as_version_two() {
        let (shared, dir) = folder();
        std::fs::write(dir.join("notices.json"), br#"{"schema":"airband.kept.notices/1","notices":[{"at":5,"how":{"how":"out-of-time"}}]}"#).unwrap();
        let notices = shared.notices();
        let why = crate::NoticeTrouble::NotChangeable;
        assert!(shared.keep_notice(NoticeShown { at: 6, how: NoticeHow::Plain { why: why.clone() } }));
        let (kept, again): (serde_json::Value, _) = (serde_json::from_slice(&std::fs::read(dir.join("notices.json")).unwrap()).unwrap(), shared.notices());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(notices, [NoticeShown { at: 5, how: NoticeHow::OutOfTime }]);
        assert_eq!(kept["schema"].as_str(), Some("airband.kept.notices/3"));
        assert_eq!(again.last(), Some(&NoticeShown { at: 6, how: NoticeHow::Plain { why } }));
    }

    /// The icon badge counts the agents waiting on him on every computer: each notification says its own
    /// computer's count, and the desk says every computer it has heard from; one not heard from keeps its last.
    #[test]
    fn the_badge_adds_each_computers_last_count_and_forgets_one_no_longer_paired() {
        let (shared, dir) = folder();
        let opened = |station: &str, asking: Option<u32>| match opened("m1", 1, "Ship it?") {
            crate::NoticeOpening::Opened { notice } => crate::NoticeOpening::Opened { notice: crate::OpenedNotice { station: station.into(), asking, ..notice } },
            other => other,
        };
        let withdrawn = |computer: &str, asking: Option<u32>| crate::NoticeOpening::Withdrawn { message: "m1".into(), tag: "t".into(), why: airband_core::radio::Withdrawn::Heard, asking: asking.map(|asking| crate::NoticeAsking { computer: computer.into(), asking }) };
        assert_eq!(shared.keep_asking_heard(opened("mini", Some(2))), Some(2));
        assert_eq!(shared.keep_asking_heard(opened("laptop", Some(1))), Some(3));
        // fewer wait on him on one: the other's count stays
        assert_eq!(shared.keep_asking_heard(withdrawn("mini", Some(0))), Some(1));
        // a count alone says the same, and is kept for no chat
        let counted = |computer: &str, asking: u32| crate::NoticeOpening::Counted { asking: crate::NoticeAsking { computer: computer.into(), asking } };
        assert_eq!(shared.keep_asking_heard(counted("mini", 2)), Some(3));
        assert!(shared.keep_arrived(counted("mini", 2), 1) && shared.arrived().is_empty());
        assert_eq!(shared.keep_asking_heard(counted("mini", 0)), Some(1));
        // from a computer that says no count, or one that could not be opened: the badge is left as it is
        assert_eq!(shared.keep_asking_heard(opened("mini", None)), None);
        assert_eq!(shared.keep_asking_heard(withdrawn("mini", None)), None);
        assert_eq!(shared.keep_asking_heard(crate::NoticeOpening::Plain { why: crate::NoticeTrouble::NotSealed }), None);
        // the desk heard from the mini only: the laptop keeps its last count
        assert_eq!(shared.keep_asking(HashMap::from([("mini".to_string(), 4)]), vec!["mini".into(), "laptop".into()]), Some(5));
        // the laptop is no longer paired: its count goes with it, and a count for it is not taken
        assert_eq!(shared.keep_asking(HashMap::from([("laptop".to_string(), 7)]), vec!["mini".into()]), Some(4));
        let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join(ASKING)).unwrap()).unwrap();
        assert_eq!(kept["schema"].as_str(), Some("airband.kept.asking/1"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_colours_kept_are_the_colours_read() {
        let (shared, dir) = folder();
        assert!(shared.colours().is_empty());
        let colours = HashMap::from([("e2e/shop".to_string(), 1), ("e2e/site".to_string(), 4)]);
        assert!(shared.keep_colours(colours.clone()));
        assert_eq!(shared.colours(), colours);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn answer_sets_are_kept_newest_first_each_once_and_only_so_many() {
        let set = |n: usize| vec![format!("yes {n}"), "no".to_string()];
        let (shared, dir) = folder();
        for n in 0..KEPT_ANSWER_SETS + 5 {
            shared.answer_sets(Some(set(n))).unwrap();
        }
        let sets = shared.answer_sets(None).unwrap().sets;
        assert_eq!(sets.len(), KEPT_ANSWER_SETS);
        assert_eq!(sets[0], set(KEPT_ANSWER_SETS + 4));
        assert_eq!(sets[KEPT_ANSWER_SETS - 1], set(5));
        // one asked again comes first, and is not kept twice
        let again = shared.answer_sets(Some(set(10))).unwrap().sets;
        assert_eq!(again[0], set(10));
        assert_eq!(again.iter().filter(|s| **s == set(10)).count(), 1);
        assert_eq!(again.len(), KEPT_ANSWER_SETS);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_change_kept_while_another_process_registers_is_seen_by_its_number_and_none_is_lost() {
        let (app, dir) = folder();
        let extension = SharedFolder::new(dir.display().to_string());
        // the app keeps its change and lets the lock go before it registers
        let mine = app.answer_sets(Some(vec!["a".into()])).unwrap();
        // so the extension is not held up meanwhile: it keeps its own, on top of the app's
        let theirs = extension.answer_sets(Some(vec!["b".into()])).unwrap();
        assert_eq!(theirs.sets, vec![vec!["b".to_string()], vec!["a".to_string()]]);
        assert!(theirs.rev > mine.rev);
        // the app's system has its sets: the number has moved on, so it registers again, as they are now
        assert_ne!(app.answer_sets_rev(), Some(mine.rev));
        assert_eq!(app.answer_sets(None).unwrap(), theirs);
        // the extension, registering last, finds its own number and is done
        assert_eq!(extension.answer_sets_rev(), Some(theirs.rev));
        // and nothing holds the lock after: another change is kept at once
        assert!(app.answer_sets(Some(vec!["c".into()])).is_some());
        std::fs::remove_dir_all(&dir).ok();
    }
}

