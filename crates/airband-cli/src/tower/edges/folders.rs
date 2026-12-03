//! Folders on this computer's disk, as the tower asks after them: whether one is there, what it really is with
//! links followed, and how he would read its path.
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

pub(in crate::tower) trait Folders: Send + Sync {
    /// Whether this folder is there now.
    fn exists(&self, folder: &str) -> bool;
    /// The folder as it really is on disk, links followed: two ways of writing one folder are one team. One that
    /// is not there any more is read by its parts, as the system reads a path.
    fn real(&self, folder: &str) -> String;
    /// The folder as he would read it: under his home it starts with `~`.
    fn shown(&self, at: &Path) -> String;
    /// What is at this path as it really is on disk, links followed, when anything is there.
    fn found(&self, path: &Path) -> Option<std::path::PathBuf>;
    /// The names of the folders inside this one he would see: none whose name starts with a dot.
    fn inside(&self, at: &Path) -> std::io::Result<Vec<String>>;
    /// Make a folder, and those it is in.
    fn make(&self, at: &Path) -> std::io::Result<()>;
}

/// This computer's own disk.
pub(in crate::tower) struct Disk;

impl Folders for Disk {
    fn exists(&self, folder: &str) -> bool {
        Path::new(folder).is_dir()
    }
    fn real(&self, folder: &str) -> String {
        let at = Path::new(folder);
        airband_io::files::real_path(at).unwrap_or_else(|_| at.components().collect()).display().to_string()
    }
    fn shown(&self, at: &Path) -> String {
        let home = crate::config::home();
        shown_under(&[airband_io::files::real_path(&home).ok(), Some(home)].into_iter().flatten().collect::<Vec<_>>(), at)
    }
    fn found(&self, path: &Path) -> Option<std::path::PathBuf> {
        airband_io::files::real_path(path).ok()
    }
    fn inside(&self, at: &Path) -> std::io::Result<Vec<String>> {
        let entries = airband_io::files::entries(at)?;
        Ok(entries.into_iter().filter(|e| e.is_dir()).filter_map(|e| Some(e.file_name()?.to_str()?.to_string())).filter(|name| !name.starts_with('.')).collect())
    }
    fn make(&self, at: &Path) -> std::io::Result<()> {
        airband_io::files::make_folder(at)
    }
}

/// How a path reads under any of these homes.
fn shown_under(homes: &[std::path::PathBuf], at: &Path) -> String {
    match homes.iter().find_map(|home| at.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => at.display().to_string(),
    }
}

/// The disk the tower's state asks: this computer's, or a stand-in in tests. What each folder really is, is asked
/// of the disk once, the first time it is seen, and kept: the tower's state asks it again and again (a team for
/// each folder in his lists), and never waits on the disk for one it has seen.
#[derive(Clone)]
pub(in crate::tower) struct Disks(pub(in crate::tower) Arc<dyn Folders>, Arc<Mutex<HashMap<String, String>>>);

impl Default for Disks {
    fn default() -> Self {
        Disks::of(Arc::new(Disk))
    }
}

impl Disks {
    pub(in crate::tower) fn of(folders: Arc<dyn Folders>) -> Disks {
        Disks(folders, Arc::default())
    }
    /// The folder as it really is on disk ([`Folders::real`]), asked of the disk the first time it is seen.
    pub(in crate::tower) fn real(&self, folder: &str) -> String {
        if let Some(real) = crate::lock::held(&self.1).get(folder) {
            return real.clone();
        }
        let real = self.0.real(folder);
        crate::lock::held(&self.1).insert(folder.to_string(), real.clone());
        real
    }
}

impl std::ops::Deref for Disks {
    type Target = dyn Folders;
    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

/// A disk that holds exactly these folders, each its own real folder, with this home.
#[cfg(test)]
pub(in crate::tower) struct FakeFolders(pub(in crate::tower) Vec<String>);

#[cfg(test)]
impl Folders for FakeFolders {
    /// Its folders are written as on any disk, `/work/shop`, and are read by their parts as this system reads a
    /// path, so on Windows `\work\shop` is the same folder.
    fn exists(&self, folder: &str) -> bool {
        self.0.iter().any(|f| self.real(f) == self.real(folder))
    }
    fn real(&self, folder: &str) -> String {
        Path::new(folder).components().collect::<std::path::PathBuf>().display().to_string()
    }
    fn shown(&self, at: &Path) -> String {
        shown_under(&["/home/him".into()], at)
    }
    fn found(&self, path: &Path) -> Option<std::path::PathBuf> {
        Some(self.real(&path.display().to_string())).filter(|f| self.exists(f)).map(Into::into)
    }
    /// The folders it holds one step inside this one.
    fn inside(&self, at: &Path) -> std::io::Result<Vec<String>> {
        Ok(self.0.iter().filter_map(|f| Path::new(f).strip_prefix(at).ok()).filter(|rest| rest.components().count() == 1).map(|rest| rest.display().to_string()).filter(|name| !name.starts_with('.')).collect())
    }
    fn make(&self, _at: &Path) -> std::io::Result<()> {
        Err(std::io::ErrorKind::ReadOnlyFilesystem.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A disk that counts how often it is asked what a folder really is.
    struct Counting(std::sync::atomic::AtomicUsize);
    impl Folders for Counting {
        fn exists(&self, _: &str) -> bool {
            true
        }
        fn real(&self, folder: &str) -> String {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            format!("/real{folder}")
        }
        fn shown(&self, at: &Path) -> String {
            at.display().to_string()
        }
        fn found(&self, path: &Path) -> Option<std::path::PathBuf> {
            Some(path.to_path_buf())
        }
        fn inside(&self, _at: &Path) -> std::io::Result<Vec<String>> {
            Ok(Vec::new())
        }
        fn make(&self, _at: &Path) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn what_a_folder_really_is_is_asked_of_the_disk_once() {
        let counting = Arc::new(Counting(Default::default()));
        let disks = Disks::of(counting.clone());
        assert_eq!(disks.real("/work/shop"), "/real/work/shop");
        assert_eq!(disks.clone().real("/work/shop"), "/real/work/shop", "a copy of the disk knows it too");
        assert_eq!(disks.real("/work/garden"), "/real/work/garden");
        assert_eq!(counting.0.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[test]
    fn a_folder_under_his_home_reads_from_the_home_and_one_elsewhere_whole() {
        let disk = FakeFolders(Vec::new());
        assert_eq!(disk.shown(Path::new("/home/him")), "~");
        assert_eq!(disk.shown(Path::new("/home/him/work/shop")), "~/work/shop");
        assert_eq!(disk.shown(Path::new("/srv/shop")), "/srv/shop");
        // read by its parts, as this system writes a path
        assert_eq!(disk.real("/work//shop/"), format!("{s}work{s}shop", s = std::path::MAIN_SEPARATOR));
    }
}
