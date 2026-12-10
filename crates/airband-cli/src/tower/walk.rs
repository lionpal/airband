//! His folders as a radio walks them to choose where a new team works, and the team made there. What is on the
//! disk is asked of the disk the tower's state asks ([`edges::folders::Folders`]).
use super::*;
use airband_core::radio::{Folder, Folders, NewProject, ProjectMade};
use std::path::{Path, PathBuf};

/// What he is told when the computer refuses airband a folder: the system said so, and its settings decide it.
const FOLDER_REFUSED: &str = "This computer's privacy settings keep airband out of this folder.";
/// What he is told when a folder does not open in time. Nothing says why, so he is told only that.
const FOLDER_SLOW: &str = "This folder did not open within five seconds.";
/// How long a folder is given to open: some computers ask him, at the computer, the first time a program opens
/// some of his folders, and the read waits for his answer.
const OPENS_WITHIN: Duration = Duration::from_secs(5);

/// Why a folder he named cannot be walked into or worked in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Unwalked {
    /// Nothing is there.
    NotThere,
    /// Something is, and it is not a folder.
    NotAFolder,
    /// The computer does not let airband open it.
    Refused,
    /// It could not be opened, for a reason the system did not say in a way he can act on.
    Unopened,
    /// It did not open in time.
    Slow,
}

impl Unwalked {
    pub(super) fn said(self) -> String {
        match self {
            Unwalked::NotThere => "That folder is not there.".into(),
            Unwalked::NotAFolder => "That is not a folder.".into(),
            Unwalked::Refused => FOLDER_REFUSED.into(),
            Unwalked::Unopened => Say::FolderUnopened.said(),
            Unwalked::Slow => FOLDER_SLOW.into(),
        }
    }
}

/// A folder on this computer, as it really is on disk (links followed). With none named, his home folder:
/// that is where a walk starts, and from there he can go up to the top and into other disks.
fn folder_at(disk: &dyn edges::folders::Folders, path: &str) -> Result<PathBuf, Unwalked> {
    let is_folder = |at: &Path| disk.exists(&at.display().to_string());
    if path.trim().is_empty() {
        // his home not being there is nothing he can act on from his phone
        return disk.found(&config::home()).filter(|home| is_folder(home)).ok_or(Unwalked::Unopened);
    }
    match disk.found(Path::new(path)) {
        Some(found) if is_folder(&found) => Ok(found),
        Some(_) => Err(Unwalked::NotAFolder),
        None => Err(Unwalked::NotThere),
    }
}

/// The folders inside one of his, for choosing where a new team works, with the team that works there (or the
/// name one would have). Read to one side and given [`OPENS_WITHIN`].
pub(super) async fn folders_under(app: &Arc<App>, under: String) -> Result<Folders, Unwalked> {
    let disk = app.read().disk.0.clone();
    let read = tokio::task::spawn_blocking(move || {
        let at = folder_at(&*disk, &under)?;
        let mut inside: Vec<Folder> = disk
            .inside(&at)
            .map_err(|e| if e.kind() == std::io::ErrorKind::PermissionDenied { Unwalked::Refused } else { Unwalked::Unopened })?
            .into_iter()
            .map(|name| Folder { path: at.join(&name).display().to_string(), name })
            .collect();
        inside.sort_by_key(|f| f.name.to_lowercase());
        Ok(Folders { path: at.display().to_string(), shown: disk.shown(&at), up: at.parent().map(|p| p.display().to_string()), folders: inside, team: String::new(), has_team: false })
    });
    let mut f = match tokio::time::timeout(OPENS_WITHIN, read).await {
        Ok(Ok(read)) => read?,
        Ok(Err(_)) => return Err(Unwalked::Unopened),
        Err(_) => return Err(Unwalked::Slow),
    };
    let (name, has_team) = app.read().folder_called(&f.path);
    (f.team, f.has_team) = (name.unwrap_or_default(), has_team.is_some());
    Ok(f)
}

/// He made a new team from a radio, or asked for another agent in one: a name, and the folder its agents work
/// in. Its first agent is started with nothing to do yet when the tower runs agents itself: the team is then
/// there to see. Which starts one, when that is not settled, is asked when he says what it should do.
pub(super) async fn new_team(app: &Arc<App>, mut new: NewProject) -> Result<ProjectMade, String> {
    // the account he picked: its tool switched to it first, and the agent is of that tool
    if let Some(id) = new.account.clone() {
        new.tool = Some(accounts::start_as(app, new.tool.as_deref(), &id).await?);
    }
    // a tool he named that this computer cannot start is refused before anything is made
    let starts = launch::starter(app, &Idea { tool: new.tool.clone(), ..Idea::default() }, None);
    if new.tool.is_some() && matches!(starts, Err(launch::Unsettled::Say(..))) {
        return Err("This computer cannot start that tool.".into());
    }
    // a new folder in the projects folder: that is made first, the first time, and tried each time
    if new.make && is_projects_folder(app, &new.folder) {
        new_project::projects_ready(app).await?;
    }
    let (id, name, folder) = team_for(app, &new)?;
    let at = folder.display().to_string();
    if !starts.is_ok_and(|(_, l)| l.held.is_some()) {
        return Ok(ProjectMade { say: Say::ProjectReady(&name).said(), team: name, id, effect: None });
    }
    let place = Place { name: name.clone(), folder: at };
    let reply = launch::launch(app, &place, &Idea { tool: new.tool.clone(), project: Some(place.clone()), settings: new.settings.clone(), ..Idea::default() }).await.unwrap_or_else(|refused| refused);
    Ok(ProjectMade { say: reply.say, team: name, id, effect: reply.effect })
}

/// Whether this is the projects folder, however it is written. Asked of the disk each time, never of what the
/// tower keeps of folders it has seen: the projects folder may not be there yet.
fn is_projects_folder(app: &App, folder: &str) -> bool {
    let projects = crate::projects::folder(&app.cfg());
    let real = |p: &Path| airband_io::files::real_path(p).ok();
    Path::new(folder.trim()) == projects || real(Path::new(folder.trim())).is_some_and(|f| Some(f) == real(&projects))
}

/// The team a new one is, and the folder it works in: its folder made or chosen, and the team that works
/// there or a new one of his name for it. Its id, what it is called, and its folder.
pub(super) fn team_for(app: &App, new: &NewProject) -> Result<(TeamId, String, PathBuf), String> {
    // a team's name is part of what its agents are called, and is said aloud: short, and written as a callsign is
    let name = TeamName::new(&new.name)?;
    let folder = project_folder(app, new)?;
    let (id, called) = project_team(app, &folder.display().to_string(), name)?;
    Ok((id, called, folder))
}

/// The folder a new team works in: one he made, called exactly as he wrote the name (one part of a path, not
/// hidden), or one he chose.
fn project_folder(app: &App, new: &NewProject) -> Result<PathBuf, String> {
    let disk = app.read().disk.0.clone();
    if !new.make {
        return if new.folder.trim().is_empty() { Err("Choose a folder for it to work in.".to_string()) } else { folder_at(&*disk, &new.folder).map_err(Unwalked::said) };
    }
    let called = Path::new(new.name.trim());
    let one_part = matches!(called.components().collect::<Vec<_>>().as_slice(), [std::path::Component::Normal(_)]);
    let last = called.file_name().filter(|n| one_part && !n.to_string_lossy().starts_with('.')).ok_or("That is not a name for a folder.")?;
    let made = folder_at(&*disk, &new.folder).map_err(Unwalked::said)?.join(last);
    // what the system said is for this computer's log; he is told it was not made
    disk.make(&made).map_err(|e| {
        log(format!("a folder for a new team could not be made ({:?})", e.kind()));
        "That folder could not be made.".to_string()
    })?;
    Ok(made)
}

/// The team a new one in this folder is: the one that already works there (another agent joins it), or a new
/// one with his name for it. Its id and what it is called.
fn project_team(app: &App, at: &str, name: TeamName) -> Result<(TeamId, String), String> {
    let mut inner = app.change();
    if let Some(team) = inner.team_at(at) {
        let called = inner.team_name(&team).map_or_else(|| name.to_string(), String::from);
        return Ok((team, called));
    }
    // the name came from his radio, so he chose it, even where it is the one the folder would give, and it
    // stays his
    let key = inner.disk.project_key(at);
    if let Some(id) = key.as_ref().and_then(|k| inner.team_keyed(k)) {
        let real = inner.disk.real(at);
        let team = inner.teams.get_mut(&id).expect("team found by key");
        team.folder.get_or_insert(real);
        return Ok((id, team.name.to_string()));
    }
    if inner.taken_here_by(name.as_str(), None, key.as_ref()) || inner.taken_there(name.as_str(), key.as_ref()) {
        return Err(Say::TeamNameTaken(name.as_str()).said());
    }
    let chosen = name;
    let called = chosen.to_string();
    let team = inner.new_folder_team(at, chosen, true);
    log(format!("a radio made the team {}", team_tag(&team)));
    Ok((team, called))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_disk(name: &str, folders: &[&str]) -> Arc<App> {
        let app = super::super::http::tests::app(name);
        app.change().disk = edges::folders::Disks::of(Arc::new(edges::folders::FakeFolders(folders.iter().map(|f| f.to_string()).collect())));
        app
    }

    #[test]
    fn an_existing_project_on_another_computer_can_use_its_team_name_here() {
        let app = on_disk("same-project", &["/work/shop", "/work/unrelated"]);
        let key = app.read().disk.project_key("/work/shop").unwrap();
        {
            let mut inner = app.change();
            inner.elsewhere.callsigns.push(Callsign { project: "shop".into(), number: "one".into(), named: false, with_team: false });
            inner.elsewhere.teams.push(airband_core::radio::KeyedTeam { name: "shop".into(), key });
        }
        let make = |folder: &str| project_team(&app, folder, TeamName::new("shop").unwrap());
        let (first, _) = make("/work/shop").unwrap();
        assert_eq!(make("/work/shop").unwrap().0, first);
        assert!(make("/work/unrelated").is_err());
    }

    #[tokio::test]
    async fn a_walk_lists_the_folders_he_would_see_by_name_and_says_why_one_cannot_be_walked() {
        let app = on_disk("walk-folders", &["/work", "/work/shop", "/work/Garden", "/work/.hidden", "/work/shop/deep"]);
        let f = folders_under(&app, "/work".into()).await.unwrap();
        assert_eq!(f.folders.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Garden", "shop"]);
        // compared as paths, part by part: on Windows the system writes them with `\`
        assert_eq!((f.up.as_deref().map(Path::new), Path::new(&f.folders[1].path)), (Some(Path::new("/")), Path::new("/work/shop")));
        assert_eq!(folders_under(&app, "/nowhere".into()).await.unwrap_err(), Unwalked::NotThere);
    }

    #[tokio::test]
    async fn a_folder_that_could_not_be_made_is_said_without_the_systems_words() {
        let app = on_disk("walk-make", &["/work"]);
        let new = NewProject { name: "shop".into(), folder: "/work".into(), make: true, tool: None, settings: Default::default(), account: None };
        assert_eq!(new_team(&app, new).await.unwrap_err(), "That folder could not be made.");
    }

    /// A new team's first agent asked for as an account this computer does not have: refused before its folder
    /// is made.
    #[tokio::test(flavor = "current_thread")]
    async fn a_new_team_as_an_account_not_here_is_refused_and_nothing_is_made() {
        let home = std::env::temp_dir().join(format!("airband-walk-account-{}", config::random_hex(4)));
        airband_io::files::make_folder(&home).unwrap();
        let home = airband_io::files::real_path(&home).unwrap();
        config::tests_home::set(home.clone());
        let app = super::super::http::tests::app("walk-account");
        let projects = crate::projects::folder(&app.cfg());
        let new = NewProject { name: "attic".into(), folder: projects.display().to_string(), make: true, tool: None, settings: Default::default(), account: Some("nobody@example.com".into()) };
        assert_eq!(new_team(&app, new).await.unwrap_err(), "That account isn't on this computer any more.");
        assert!(!home.join("airband").join("attic").exists());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_new_folder_in_the_projects_folder_from_the_phone_makes_that_folder_first() {
        let home = std::env::temp_dir().join(format!("airband-walk-projects-{}", config::random_hex(4)));
        airband_io::files::make_folder(&home).unwrap();
        let home = airband_io::files::real_path(&home).unwrap();
        config::tests_home::set(home.clone());
        let app = super::super::http::tests::app("walk-projects");
        let projects = crate::projects::folder(&app.cfg());
        assert!(!projects.exists());
        let new = NewProject { name: "attic".into(), folder: projects.display().to_string(), make: true, tool: None, settings: Default::default(), account: None };
        let made = new_team(&app, new).await.expect("made");
        assert_eq!(made.team, "attic");
        assert!(home.join("airband").join("attic").is_dir());
    }
}
