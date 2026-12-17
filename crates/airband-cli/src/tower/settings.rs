//! The tower's settings while it runs: the one way to them. They are read from the file again whenever it has
//! changed (`airband pair`, `airband keys` and `airband setup` write it from other processes), and changed
//! here by writing the file first and only then using the new settings, so the tower never uses settings it
//! could not keep. The file is looked at by [`Settings::look`], every second while the tower runs
//! (`serve::LOOKS`); asking for the settings never touches the disk, so they can be asked for anywhere, under
//! any lock.
//!
//! Settings read without their keys (the keychain could not be read this time) are never put in place of ones
//! that have them: the tower goes on with the last it had, and says why it could not read them again.
use super::*;
use crate::providers::Trouble;
use std::sync::RwLock;
use std::path::PathBuf;
use std::time::SystemTime;

pub(crate) struct Settings {
    now: RwLock<Now>,
    /// Why what reads could not, the last time it was asked: said to him on his phone, and gone when it next
    /// answers. Nothing else is asked in its place.
    failed: Mutex<Option<Trouble>>,
    /// Held while the file is looked at and read: two looks never read it at once, and nothing else waits on a
    /// look but another look.
    looking: Mutex<()>,
    /// The model the tower runs on this computer, when that is what reads.
    pub(crate) local: Arc<local::Local>,
    pub(super) standby: Arc<judge::standby::Standby>,
    /// The processes a model that is a program is run as.
    pub(super) procs: Arc<dyn edges::procs::Procs + Send>,
}

/// How often the file is looked at for a change while the tower runs.
pub(super) const LOOK_EVERY: Duration = Duration::from_secs(1);

struct Now {
    cfg: Arc<Config>,
    /// The file's stamp when `cfg` was read or written: a file with another one is read again.
    stamp: Option<SystemTime>,
    /// Why the file could not be read again, the last time it was tried: nothing while it could.
    unread: Option<String>,
    /// The file these settings are read from: none for settings made for a test, which are never read again.
    file: Option<PathBuf>,
}

impl Settings {
    /// The settings the tower started with, read with their keys. Which version of the file they came from is
    /// not known here: a stamp taken now could be of a file another process (`airband pair`) wrote since they
    /// were read, and its change would never be read. So none is kept, and the first look reads the file again.
    pub(crate) fn new(cfg: Config) -> Settings {
        let settings = Settings { now: RwLock::new(Now { cfg: Arc::new(cfg), stamp: None, unread: None, file: Some(config::file()) }), failed: Mutex::new(None), looking: Mutex::new(()), local: Default::default(), standby: Default::default(), procs: Arc::new(edges::procs::SystemProcs) };
        settings.look();
        settings
    }

    /// The settings now, as the file last read had them with its keys; the last ones the tower had otherwise.
    /// Never reads the file: [`Settings::look`] does.
    pub(crate) fn current(&self) -> Arc<Config> {
        crate::lock::read(&self.now).cfg.clone()
    }

    /// Look at the file, and read it again when it has changed since it was last read. The file is read with
    /// only the look held; the settings are swapped for the new ones in a moment, so nothing that asks for them
    /// waits on the disk.
    pub(crate) fn look(&self) {
        let Some(file) = crate::lock::read(&self.now).file.clone() else { return };
        let _one = crate::lock::held(&self.looking);
        let stamp = config::stamp_of(&file);
        if crate::lock::read(&self.now).stamp == stamp {
            return;
        }
        let read = config::read_from(&file).and_then(|cfg| cfg.ok_or_else(|| "it is not there".to_string()));
        let mut now = crate::lock::write(&self.now);
        // a model this tower ran for what read until now is stopped once something else reads (as `airband
        // model` from his terminal chose): it would hold gigabytes of memory for nobody
        let mut stop_local = false;
        match read {
            Ok(cfg) if cfg.keyless.is_none() => {
                stop_local = crate::tower::judge::local_model(&now.cfg.summarizer).is_some() && crate::tower::judge::local_model(&cfg.summarizer).is_none();
                self.standby.clear();
                now.cfg = Arc::new(cfg);
                now.unread = None;
            }
            Ok(cfg) => {
                let why = cfg.keyless.unwrap_or_default();
                if now.unread.as_deref() != Some(why.as_str()) {
                    log(format!("the settings changed, and their keys could not be read: going on with the ones before ({why})"));
                }
                now.unread = Some(why);
            }
            Err(why) => {
                if now.unread.as_deref() != Some(why.as_str()) {
                    log(format!("the settings changed, and the file could not be read: going on with the ones before ({why})"));
                }
                now.unread = Some(why);
            }
        }
        // tried for this version of the file: it is tried again when it changes again
        now.stamp = stamp;
        drop(now);
        if stop_local {
            self.local.stop();
        }
    }

    /// Why the settings could not be read again, the last time the file changed. Nothing while they could.
    pub(crate) fn unread(&self) -> Option<String> {
        self.look();
        crate::lock::read(&self.now).unread.clone()
    }

    /// Change the settings: the change is made to the settings now, written, and used from then on only once it
    /// is written. When it cannot be written, nothing changes.
    /// The file is held while it is read, changed and written: what another process wrote is read first and
    /// changed, never written over.
    pub(crate) fn change<R>(&self, f: impl FnOnce(&mut Config) -> R) -> Result<R, String> {
        let file = crate::lock::read(&self.now).file.clone();
        // the file these settings were read from, held and written: never another (a test's settings never
        // touch his own)
        let held = match &file {
            Some(file) => Some((config::hold_at(file)?, file.clone())),
            None => None,
        };
        // read again now it is held: the settings as the file has them this moment
        let why = self.unread();
        let mut cfg = (*self.current()).clone();
        if let Some(why) = why {
            return Err(Say::SettingsUnread(&why).said());
        }
        let made = f(&mut cfg);
        if let Some((held, file)) = &held {
            config::save_at(&cfg, file, held)?;
        }
        let mut now = crate::lock::write(&self.now);
        self.standby.clear();
        now.cfg = Arc::new(cfg);
        now.stamp = file.as_deref().and_then(config::stamp_of);
        Ok(made)
    }

    /// What reads for the tower now.
    pub(crate) fn reader(&self) -> Summarizer {
        self.current().summarizer.clone()
    }

    /// Why what reads could not, the last time it was asked.
    pub(crate) fn failed(&self) -> Option<Trouble> {
        *crate::lock::held(&self.failed)
    }

    /// What became of the last time what reads was asked: a failure is kept until it next answers.
    pub(crate) fn asked(&self, failed: Option<Trouble>) {
        *crate::lock::held(&self.failed) = failed;
    }

    /// Settings as given, never read from the file again or written to it: for a command that asks one
    /// question, and for tests.
    pub(crate) fn held(cfg: Config) -> Settings {
        Settings { now: RwLock::new(Now { cfg: Arc::new(cfg), stamp: None, unread: None, file: None }), failed: Mutex::new(None), looking: Mutex::new(()), local: Default::default(), standby: Default::default(), procs: Arc::new(edges::procs::SystemProcs) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings read from a file of a test's own, never written.
    fn reading(cfg: Config, file: &std::path::Path) -> Settings {
        Settings { now: RwLock::new(Now { cfg: Arc::new(cfg), stamp: config::stamp_of(file), unread: None, file: Some(file.to_path_buf()) }), failed: Mutex::new(None), looking: Mutex::new(()), local: Default::default(), standby: Default::default(), procs: Arc::new(edges::procs::SystemProcs) }
    }

    fn write(file: &std::path::Path, text: &str, age: u64) {
        std::fs::write(file, text).unwrap();
        // a stamp of its own for each version, however fast they are written
        let at = SystemTime::now() - std::time::Duration::from_secs(age);
        std::fs::File::options().write(true).open(file).unwrap().set_modified(at).unwrap();
    }

    #[test]
    fn a_pairing_added_while_the_tower_runs_is_in_the_settings_the_relay_link_and_push_read() {
        let dir = std::env::temp_dir().join(format!("airband-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        let start = r#"{"token":"own","radio_token":"radio","pairings":[]}"#;
        write(&file, start, 60);
        let settings = reading(config::read_from(&file).unwrap().unwrap(), &file);
        assert!(settings.current().pairings.is_empty());
        // `airband pair`, from another process
        write(&file, r#"{"token":"own","radio_token":"radio","pairings":[{"name":"phone","secret":"00"}]}"#, 30);
        assert!(settings.current().pairings.is_empty(), "asking for the settings never reads the file");
        settings.look();
        assert_eq!(settings.current().pairings.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["phone"]);
        // a file that cannot be read is said, and the settings before go on being used
        write(&file, "{ not settings", 10);
        settings.look();
        assert_eq!(settings.current().pairings.len(), 1);
        assert!(settings.unread().is_some());
        // and one that can be read again is used again
        write(&file, start, 0);
        settings.look();
        assert!(settings.current().pairings.is_empty() && settings.unread().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_change_is_written_to_the_file_the_settings_came_from_and_never_another() {
        let home = std::env::temp_dir().join(format!("airband-change-home-{}", config::random_hex(4)));
        config::tests_home::set(home.clone());
        let dir = std::env::temp_dir().join(format!("airband-change-{}", config::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        crate::vault::tests_folder::set(dir.clone());
        let file = dir.join("config.json");
        write(&file, r#"{"token":"own","radio_token":"radio","pairings":[]}"#, 60);
        let settings = reading(config::read_from(&file).unwrap().unwrap(), &file);
        settings.change(|c| c.station = Some("Changed".into())).unwrap();
        assert_eq!(config::read_from(&file).unwrap().unwrap().station.as_deref(), Some("Changed"));
        assert!(!config::file().exists(), "the settings of the home were not written");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A pairing written by `airband pair` between the tower reading its settings and keeping them is read,
    /// never taken as the version the tower already has.
    #[test]
    fn a_pairing_written_while_the_tower_starts_is_served() {
        let home = std::env::temp_dir().join(format!("airband-start-home-{}", config::random_hex(4)));
        config::tests_home::set(home.clone());
        crate::vault::tests_folder::set(home.clone());
        std::fs::create_dir_all(config::dir()).unwrap();
        write(&config::file(), r#"{"token":"own","radio_token":"radio","pairings":[]}"#, 60);
        let read_at_start = config::read_from(&config::file()).unwrap().unwrap();
        // `airband pair`, from another process, before the tower has kept what it read
        write(&config::file(), r#"{"token":"own","radio_token":"radio","pairings":[{"name":"test","secret":"00"}]}"#, 0);
        let settings = Settings::new(read_at_start);
        assert_eq!(settings.current().pairings.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["test"]);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_failure_of_what_reads_is_kept_until_it_answers() {
        let settings = Settings::held(serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap());
        settings.asked(Some(Trouble::Unreachable));
        assert_eq!(settings.failed(), Some(Trouble::Unreachable));
        settings.asked(None);
        assert_eq!(settings.failed(), None);
    }
}
