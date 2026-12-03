//! His teams: the table of them by id, what each is called and how a name is chosen, how one is made, renamed and
//! settled at the start, and the listings of the places a new agent can be started in.
use super::*;

/// A place a new agent can be started in: what it is called, and its folder. Its team is the folder's, made
/// when an agent is started there if there is none yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) name: String,
    pub(super) folder: String,
}

/// One folder in the recent list, shown as he would read its path.
fn recent_folder(disk: &dyn super::edges::folders::Folders, folder: String, name: String, team: Option<TeamId>, tools: Vec<String>, at: u64) -> airband_core::radio::RecentFolder {
    airband_core::radio::RecentFolder { shown: disk.shown(std::path::Path::new(&folder)), name, team, tools, at, folder }
}

impl Inner {
    /// What the team with this id is called. Empty for an id that is no team of his.
    pub(super) fn team_name(&self, id: &TeamId) -> Option<&str> {
        self.teams.get(id).map(|t| t.name.as_str())
    }
    /// The id of the team that works in this folder, if one does.
    pub(super) fn team_at(&self, folder: &str) -> Option<TeamId> {
        let real = self.disk.real(folder);
        self.teams.iter().find(|(_, t)| t.folder.as_deref() == Some(real.as_str())).map(|(id, _)| id.clone())
    }
    /// The id of the team called this, if one is. Names are kept distinct, so there is at most one.
    pub(super) fn team_called(&self, name: &str) -> Option<TeamId> {
        self.teams.iter().find(|(_, t)| t.name == name).map(|(id, _)| id.clone())
    }
    /// What a new team in this folder would be called: the plainest name from its path that no other team of
    /// his has. A name another team on this computer has takes the parent folder's name in front ("work shop");
    /// one only a team on another of his computers has takes this computer's name in front instead ("laptop
    /// shop"). Nothing when the path has no name in it (the top of a disk).
    pub(super) fn name_for_folder(&self, folder: &str) -> Option<TeamName> {
        let real = self.disk.real(folder);
        let real_id = TeamId::new(real.clone());
        let here = |name: &TeamName| self.taken_here(name.as_str(), Some(&real_id));
        let there = |name: &TeamName| self.taken_there(name.as_str());
        let names = airband_core::routing::team_names(&real);
        let plainest = names.first()?;
        if !here(plainest) && there(plainest) {
            let on = airband_core::routing::team_on(&self.here, plainest);
            if !here(&on) && !there(&on) {
                return Some(on);
            }
        }
        // every name the folder's path gives, then each with this computer's name in front; the first that no
        // other team of his has. None when all are taken: the caller says so, and no clash is kept.
        let on_here: Vec<TeamName> = names.iter().map(|n| airband_core::routing::team_on(&self.here, n)).collect();
        names.iter().chain(on_here.iter()).find(|n| !here(n) && !there(n)).cloned()
    }
    /// Has a team on this computer this name, other than the team `except` (by id)?
    fn taken_here(&self, name: &str, except: Option<&TeamId>) -> bool {
        self.teams.iter().any(|(id, t)| t.name == name && Some(id) != except)
    }
    /// Has a team on another of his computers this name?
    fn taken_there(&self, name: &str) -> bool {
        self.elsewhere.iter().any(|c| c.project == name)
    }
    /// Can a team take this name: no other team of his, here (other than `except`, by id) or on another of his
    /// computers, has it?
    fn name_free(&self, name: &str, except: Option<&TeamId>) -> bool {
        !self.taken_here(name, except) && !self.taken_there(name)
    }
    /// A name chosen for a team (by him, by a model, in the configuration) as it is kept: written as a callsign
    /// writes it, short, and no other team's, here (but `except`'s) or on another of his computers. The one
    /// check every chosen name goes through; `Err` says why it cannot be.
    pub(super) fn chosen_team(&self, name: &str, except: Option<&TeamId>) -> Result<TeamName, String> {
        let name = TeamName::new(name)?;
        if self.name_free(name.as_str(), except) { Ok(name) } else { Err(Say::TeamNameTaken(name.as_str()).said()) }
    }
    /// A new team in a folder, called `name`, with `named` when he chose that name. Its id: the folder as it
    /// really is. The one way a folder's team is made.
    pub(super) fn new_folder_team(&mut self, folder: &str, name: TeamName, named: bool) -> TeamId {
        let real = self.disk.real(folder);
        let id = TeamId::new(real.clone());
        self.teams.insert(id.clone(), Team { name, folder: Some(real), named });
        id
    }
    /// The team for a folder: the one that works there, or a new one, named as [`Self::name_for_folder`] says.
    /// Its id. Nothing when the folder has no name to give a team.
    pub(super) fn folder_team(&mut self, folder: &str) -> Option<TeamId> {
        if let Some(id) = self.team_at(folder) {
            return Some(id);
        }
        let name = self.name_for_folder(folder)?;
        Some(self.new_folder_team(folder, name, false))
    }
    /// A new team with no folder, called `name`, with `named` when he chose that name. A name a team already
    /// has is refused: a new team is never an old one by another way. Its id.
    pub(super) fn new_team(&mut self, name: &str, named: bool) -> Result<TeamId, String> {
        let name = self.chosen_team(name, None)?;
        let id = TeamId::new(format!("team-{}", config::random_hex(8)));
        self.teams.insert(id.clone(), Team { name, folder: None, named });
        Ok(id)
    }
    /// The team he means by a name he gave (the name an agent was started under, a team he moved one to from a
    /// radio): the team on this computer that has exactly that name, or a new one with no folder, his. `Err`
    /// says why it can be neither.
    pub(super) fn team_he_named(&mut self, name: &str) -> Result<TeamId, String> {
        let name = TeamName::new(name)?;
        match self.team_called(name.as_str()) {
            Some(id) => Ok(id),
            None => self.new_team(name.as_str(), true),
        }
    }
    /// A radio said which names his other computers use. A team here whose name a team there has takes another
    /// unless he gave it the name, and any agent here given one of those callsigns by number takes the next free
    /// number. Returns whether anything was renamed.
    pub(super) fn taken_elsewhere(&mut self, there: &[Callsign]) -> bool {
        self.elsewhere = there.to_vec();
        let theirs: BTreeSet<&str> = there.iter().map(|c| c.project.as_str()).collect();
        let clashing_teams: Vec<TeamId> = self.teams.iter().filter(|(_, t)| theirs.contains(t.name.as_str()) && !t.named).map(|(id, _)| id.clone()).collect();
        let mut renamed = false;
        for id in clashing_teams {
            let Some(name) = self.teams.get(&id).map(|t| t.name.clone()) else { continue };
            let on = airband_core::routing::team_on(&self.here, &name);
            let to = if self.name_free(on.as_str(), Some(&id)) {
                Some(on)
            } else {
                // this computer's name is not enough: the folder's own path, as for any new team
                self.teams.get(&id).and_then(|t| t.folder.clone()).and_then(|f| self.name_for_folder(&f))
            };
            match to {
                Some(to) => renamed |= self.set_team_name(&id, &to),
                None => log(format!("the team {} has the name of a team on another computer, and no other name is free for it: rename one of them", team_tag(&id))),
            }
        }
        let clashing: Vec<String> = self.sessions.iter().filter(|s| s.callsign.numbered() && there.contains(&s.callsign)).map(|s| s.agent.id.clone()).collect();
        for id in &clashing {
            let Some(project) = self.find(id).map(|s| s.callsign.project.clone()) else { continue };
            let free = self.next_free(&project, None, &[]);
            self.rename(id, free);
        }
        renamed || !clashing.is_empty()
    }
    /// He renamed a team, by its id. Only what it is called changes: its agents, its folder and its colour stay
    /// with it. Returns the name it now has.
    pub(super) fn rename_team(&mut self, team: &TeamId, to: &str) -> Result<TeamName, String> {
        if !self.teams.contains_key(team) {
            return Err(Say::TeamGone.said());
        }
        // whether another team has the name is asked once, as it is given
        let to = TeamName::new(to)?;
        if !self.set_team_name(team, &to) {
            return Err(Say::TeamNameTaken(to.as_str()).said());
        }
        if let Some(t) = self.teams.get_mut(team) {
            t.named = true;
        }
        log(format!("the team {} has a new name", team_tag(team)));
        Ok(to)
    }
    /// A team is called something else: its agents take the new name, the numbers and the names he gave them
    /// staying as they were, and every line of the team is sent to the radios again.
    ///
    /// A name another team of his has, here or on another computer, is refused and said, so no two teams ever
    /// share one whichever way the name came. Returns whether it was given.
    fn set_team_name(&mut self, team: &TeamId, to: &TeamName) -> bool {
        if !self.name_free(to.as_str(), Some(team)) {
            log(format!("the team {} was not renamed: another team of yours has that name", team_tag(team)));
            return false;
        }
        let Some(t) = self.teams.get_mut(team) else { return false };
        if &t.name == to {
            return true;
        }
        t.name = to.clone();
        // each keeps its number or the name he gave it under the new name when nobody else has that, else the next free
        let ids: Vec<String> = self.sessions.iter().filter(|s| s.team == *team).map(|s| s.agent.id.clone()).collect();
        for id in ids {
            let Some(was) = self.find(&id).map(|s| s.callsign.clone()) else { continue };
            let same = Callsign { project: to.to_string(), ..was };
            let callsign = if self.callsign_free(&same, Some(&id)) { same } else { self.next_free(to.as_str(), Some(&id), &[]) };
            self.rename(&id, callsign);
        }
        let lines: Vec<String> = self.log.iter().filter(|e| e.team.as_ref() == Some(team)).map(|e| e.id.clone()).collect();
        for line in lines {
            self.touch(&line);
        }
        true
    }
    /// His teams as a start finds them: the kept ones settled, then the configuration's teams (`listed`).
    pub(super) fn teams_at_start(&mut self, listed: &BTreeMap<String, String>) {
        self.settle_teams();
        self.configure_teams(listed);
    }
    /// The teams the configuration lists, by name with their folders: each is his team in that folder. The name
    /// is given when the team is made; a team the tower already keeps keeps the name it has, whether he gave it
    /// or the tower chose it to stay distinct from his other computers' teams. One whose name cannot be a team's,
    /// or that another team already has, is left out and said in the log.
    pub(super) fn configure_teams(&mut self, listed: &BTreeMap<String, String>) {
        for (name, folder) in listed {
            let id = TeamId::new(self.disk.real(folder));
            if self.teams.contains_key(&id) {
                continue;
            }
            match self.chosen_team(name, Some(&id)) {
                Ok(name) => {
                    self.new_folder_team(folder, name, false);
                }
                Err(_) => log(format!("a configured team ({}) is left out: its name cannot be used", team_tag(&id))),
            }
        }
    }
    /// Each kept agent whose team is gone goes back to its own folder's team, or is let go; a placement in a
    /// team that is gone is forgotten; each agent nobody moved goes back to its own folder's team.
    pub(super) fn settle_teams(&mut self) {
        let unteamed: Vec<(String, Option<String>)> = self.sessions.iter().filter(|s| !self.teams.contains_key(&s.team)).map(|s| (s.agent.id.clone(), s.agent.cwd.clone())).collect();
        for (id, cwd) in unteamed {
            match cwd.and_then(|cwd| self.folder_team(&cwd)) {
                Some(team) => {
                    if let Some(s) = self.session(&id) {
                        s.team = team;
                    }
                }
                None => {
                    log(format!("a kept agent ({}) is let go: its team is gone and it has no folder to give it one", short_id(&id)));
                    self.sessions.retain(|s| s.agent.id != id);
                }
            }
        }
        let teams = &self.teams;
        self.placed.retain(|_, p| teams.contains_key(&p.team));
        let strays: Vec<(String, String)> = self.sessions.iter().filter(|s| s.moved.is_none() && s.agent.name.is_none()).filter_map(|s| s.agent.cwd.clone().map(|cwd| (s.agent.id.clone(), cwd))).collect();
        for (id, cwd) in strays {
            if let Some(team) = self.folder_team(&cwd) {
                self.move_to(&id, &team, Mover::Tower);
                if let Some(s) = self.session(&id) {
                    s.moved = None;
                }
            }
        }
    }
    /// Teams nothing uses any more are let go. A team is kept while any of these holds, all facts the tower
    /// keeps: an agent is in it; an agent that went away was put in it; a line in the chat is of it; its folder
    /// is still on disk. So a folder's team lasts as long as its folder, and a team with no folder (one he named)
    /// lasts while it has agents or lines. Returns whether any was let go.
    pub(super) fn drop_unused_teams(&mut self, missing: &BTreeSet<String>) -> bool {
        let unused: Vec<TeamId> = self.unused_teams(missing).cloned().collect();
        for id in &unused {
            if self.teams.remove(id).is_some() {
                log(format!("the team {} is let go: nothing is in it and its folder is gone", team_tag(id)));
            }
        }
        !unused.is_empty()
    }
    /// The teams nothing uses any more, when these folders are not on the disk.
    pub(super) fn unused_teams<'a>(&'a self, missing: &'a BTreeSet<String>) -> impl Iterator<Item = &'a TeamId> + 'a {
        self.teams
            .iter()
            .filter(move |(id, t)| {
                t.live_folder(missing).is_none()
                    && !self.sessions.iter().any(|s| s.team == **id)
                    && !self.placed.values().any(|p| p.team == **id)
                    && !self.log.iter().any(|e| e.team.as_ref() == Some(*id))
            })
            .map(|(id, _)| id)
    }
    /// His teams that have a folder, by what each is called, with the folder: what the configuration lists
    /// and wherever agents have been seen. A team whose folder has gone is not offered.
    pub(super) fn folder_teams(&self) -> BTreeMap<String, String> {
        self.teams.values().filter_map(|t| t.live_folder(&self.missing).map(|f| (t.name.to_string(), f))).collect()
    }
    /// What a folder is called in his lists: by the team that works there, or by the name one would have, and
    /// whether there is one. Nothing for a folder with no name to give a team.
    pub(super) fn folder_called(&self, folder: &str) -> (Option<String>, Option<TeamId>) {
        match self.team_at(folder).and_then(|id| self.teams.get(&id).map(|t| (id, t))) {
            Some((id, team)) => (Some(team.name.to_string()), Some(id)),
            None => (self.name_for_folder(folder).map(TeamName::into_string), None),
        }
    }
    /// How many of the folders his coding tools have lately worked in are offered as places to start an agent,
    /// besides his teams.
    const LAUNCHABLE_FOLDERS: usize = 20;
    /// How many of the folders his coding tools have had sessions in are looked at, newest first.
    const RECENT_FOLDERS: usize = 60;
    /// Where a new agent can be started: his teams, then the folders his coding tools have lately had sessions
    /// in, each by the name a team there would have. Every folder is listed once; one whose name another place
    /// in the list already has is called by where it is instead, so none is left out and none is taken for another.
    /// `worked`: the folders his coding tools have had sessions in ([`super::Worked`]).
    pub(super) fn launchable(&self, worked: &[Worked]) -> Vec<Place> {
        let mut all: Vec<Place> = self.folder_teams().into_iter().map(|(name, folder)| Place { name, folder }).collect();
        for recent in self.recent(worked).into_iter().filter(|r| r.team.is_none() && !r.name.is_empty()).take(Self::LAUNCHABLE_FOLDERS) {
            if all.iter().any(|p| self.disk.real(&p.folder) == self.disk.real(&recent.folder)) {
                continue;
            }
            let name = if all.iter().any(|p| p.name == recent.name) { recent.shown } else { recent.name };
            all.push(Place { name, folder: recent.folder });
        }
        all
    }
    /// The place of one of his teams, by its id, when it has a folder that is there.
    pub(super) fn team_place(&self, id: &TeamId) -> Option<Place> {
        let team = self.teams.get(id)?;
        team.live_folder(&self.missing).map(|folder| Place { name: team.name.to_string(), folder })
    }
    /// The folders his coding tools have had sessions in, newest first, with his teams: one that has a team
    /// is called by it, and a team no tool has a record of comes last.
    pub(super) fn recent(&self, worked: &[Worked]) -> Vec<airband_core::radio::RecentFolder> {
        let teams = self.folder_teams();
        let mut all: Vec<airband_core::radio::RecentFolder> = worked
            .iter()
            .take(Self::RECENT_FOLDERS)
            .cloned()
            .map(|(folder, tools, at)| {
                let (name, team) = self.folder_called(&folder);
                recent_folder(&*self.disk, folder, name.unwrap_or_default(), team, tools, at)
            })
            .collect();
        for (name, folder) in teams {
            if !all.iter().any(|r| self.disk.real(&r.folder) == self.disk.real(&folder)) {
                let id = self.team_at(&folder);
                all.push(recent_folder(&*self.disk, folder, name, id, Vec::new(), 0));
            }
        }
        all
    }
}
