//! Folders on this computer's disk, as the tower asks after them: whether one is there, what it really is with
//! links followed, and how he would read its path.
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use airband_core::routing::TeamKey;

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
    /// Which project this folder is, the same on every computer of his ([`TeamKey`]): its git project's remote,
    /// else where the folder is under his home. Nothing for a folder with no name to key it by.
    fn project_key(&self, folder: &str) -> Option<TeamKey> {
        TeamKey::of_folder(&self.shown(Path::new(folder)))
    }
}

/// The git project a folder is in, by the configuration that names its remotes: found in the folder or one above
/// it, below his home (a home that is itself a git project, for his settings, is no project of the folders in
/// it). A worktree's `.git` is a file that says where its own folder is, and that one says where the project's
/// configuration is.
fn git_config(folder: &Path, home: &Path) -> Option<String> {
    let read = |p: &Path| airband_io::files::read_text(p).ok().flatten();
    for dir in folder.ancestors() {
        if dir == home || dir.parent().is_none() {
            return None;
        }
        let dot = dir.join(".git");
        if let Some(config) = read(&dot.join("config")) {
            return Some(config);
        }
        let Some(pointer) = read(&dot) else { continue };
        let gitdir = dir.join(pointer.lines().next()?.strip_prefix("gitdir:")?.trim());
        let common = read(&gitdir.join("commondir")).map(|c| gitdir.join(c.trim())).unwrap_or(gitdir);
        return read(&common.join("config"));
    }
    None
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
    fn project_key(&self, folder: &str) -> Option<TeamKey> {
        let home = airband_io::files::real_path(&crate::config::home()).unwrap_or_else(|_| crate::config::home());
        let at = airband_io::files::real_path(Path::new(folder)).unwrap_or_else(|_| folder.into());
        git_config(&at, &home).and_then(|c| TeamKey::of_git_config(&c)).or_else(|| TeamKey::of_folder(&self.shown(&at)))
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
pub(in crate::tower) struct Disks(pub(in crate::tower) Arc<dyn Folders>, Arc<Mutex<HashMap<String, String>>>, Arc<Mutex<HashMap<String, Option<TeamKey>>>>);

impl Default for Disks {
    fn default() -> Self {
        Disks::of(Arc::new(Disk))
    }
}

impl Disks {
    pub(in crate::tower) fn of(folders: Arc<dyn Folders>) -> Disks {
        Disks(folders, Arc::default(), Arc::default())
    }
    /// Which project a folder is ([`Folders::project_key`]), asked of the disk the first time it is seen.
    pub(in crate::tower) fn project_key(&self, folder: &str) -> Option<TeamKey> {
        if let Some(key) = crate::lock::held(&self.2).get(folder) {
            return key.clone();
        }
        let key = self.0.project_key(folder);
        crate::lock::held(&self.2).insert(folder.to_string(), key.clone());
        key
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

    /// A throwaway folder for one test, under the system's temporary folder.
    fn scratch(name: &str) -> std::path::PathBuf {
        let at = std::env::temp_dir().join(format!("airband-key-{name}-{}", crate::config::random_hex(6)));
        airband_io::files::make_folder(&at).unwrap();
        airband_io::files::real_path(&at).unwrap()
    }

    #[test]
    fn a_folder_in_a_git_project_with_a_remote_is_keyed_by_the_remote_on_every_computer() {
        let home = scratch("home");
        let config = "[remote \"origin\"]\n\turl = git@github.com:him/shop.git\n";
        // two clones of one project in different places, as on two of his computers, and a worktree of one
        for clone in ["laptop/shop", "mini/code/shop-main"] {
            airband_io::files::make_folder(&home.join(clone).join(".git")).unwrap();
            airband_io::files::write_atomic(&home.join(clone).join(".git/config"), config).unwrap();
            airband_io::files::make_folder(&home.join(clone).join("apps/web")).unwrap();
        }
        let worktree_git = home.join("laptop/shop/.git/worktrees/teams");
        airband_io::files::make_folder(&worktree_git).unwrap();
        airband_io::files::write_atomic(&worktree_git.join("commondir"), "../..\n").unwrap();
        airband_io::files::make_folder(&home.join("shop-teams")).unwrap();
        airband_io::files::write_atomic(&home.join("shop-teams/.git"), format!("gitdir: {}\n", worktree_git.display())).unwrap();
        let want = Some(TeamKey::Remote("github.com/him/shop".into()));
        for at in ["laptop/shop", "laptop/shop/apps/web", "mini/code/shop-main", "shop-teams"] {
            let found = git_config(&home.join(at), &home).and_then(|c| TeamKey::of_git_config(&c));
            assert_eq!(found, want, "{at}");
        }
        // a folder in no project has none, and a home that is itself a project is no project of the folders in it
        airband_io::files::make_folder(&home.join("notes")).unwrap();
        assert_eq!(git_config(&home.join("notes"), &home), None);
        airband_io::files::make_folder(&home.join(".git")).unwrap();
        airband_io::files::write_atomic(&home.join(".git/config"), "[remote \"origin\"]\n\turl = https://github.com/him/dotfiles\n").unwrap();
        assert_eq!(git_config(&home.join("notes"), &home), None);
        // a folder in no project is keyed by where it is under his home
        assert_eq!(FakeFolders(Vec::new()).project_key("/home/him/Work/Notes"), Some(TeamKey::Folder("work/notes".into())));
        let _ = airband_io::files::remove_folder(&home);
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
