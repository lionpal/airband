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
    /// Which project a team is, by its id ([`Team::key`]).
    pub(super) fn key_of(&self, id: &TeamId) -> Option<&TeamKey> {
        self.teams.get(id).and_then(|t| t.key.as_ref())
    }
    /// The team here of this project, if there is one: the first by id, when two were made before keys.
    pub(super) fn team_keyed(&self, key: &TeamKey) -> Option<TeamId> {
        self.teams.iter().find(|(_, t)| t.key.as_ref() == Some(key)).map(|(id, _)| id.clone())
    }
    /// The team here of this project, or a new one with no folder: called what he called it, else by the key
    /// ([`TeamKey::name`]), with this computer's name in front when another team of his has that name. Nothing
    /// when no name is free for it.
    pub(super) fn team_for_key(&mut self, key: &TeamKey) -> Option<TeamId> {
        if let Some(id) = self.team_keyed(key) {
            return Some(id);
        }
        let his = self.team_choices.name_of(key).and_then(|n| TeamName::new(n).ok());
        let plain = his.clone().or_else(|| key.name())?;
        let free = |n: &TeamName| !self.taken_here_by(n.as_str(), None, Some(key)) && !self.taken_there(n.as_str(), Some(key));
        let on = airband_core::routing::team_on(&self.here, &plain);
        let name = [plain, on].into_iter().find(free)?;
        let id = TeamId::new(format!("team-{}", config::random_hex(8)));
        let colour = self.team_choices.colour_of(key);
        self.teams.insert(id.clone(), Team { named: his.as_ref() == Some(&name), name, folder: None, key: Some(key.clone()), colour });
        Some(id)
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
        let key = self.disk.project_key(folder);
        let here = |name: &TeamName| self.taken_here_by(name.as_str(), Some(&real_id), key.as_ref());
        let there = |name: &TeamName| self.taken_there(name.as_str(), key.as_ref());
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
    /// Has a team on this computer this name, other than the team `except` (by id) and those of the project
    /// `key`, which are the same team?
    pub(super) fn taken_here_by(&self, name: &str, except: Option<&TeamId>, key: Option<&TeamKey>) -> bool {
        self.teams.iter().any(|(id, t)| t.name == name && Some(id) != except && (key.is_none() || t.key.as_ref() != key))
    }
    /// Has a team on another of his computers this name, other than one of the project `key`? A name is taken
    /// unless every team there that has it is said to be of that project.
    pub(super) fn taken_there(&self, name: &str, key: Option<&TeamKey>) -> bool {
        if !self.elsewhere.callsigns.iter().any(|c| c.project == name) {
            return false;
        }
        let Some(key) = key else { return true };
        let theirs: Vec<&airband_core::radio::KeyedTeam> = self.elsewhere.teams.iter().filter(|t| t.name == name).collect();
        theirs.is_empty() || theirs.iter().any(|t| t.key != *key)
    }
    /// Can a team take this name: no other team of his, here (other than `except`, by id) or on another of his
    /// computers, has it, but one of the same project?
    fn name_free(&self, name: &str, except: Option<&TeamId>) -> bool {
        let key = except.and_then(|e| self.key_of(e));
        !self.taken_here_by(name, except, key) && !self.taken_there(name, key)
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
        let key = self.disk.project_key(folder);
        let colour = key.as_ref().and_then(|k| self.team_choices.colour_of(k));
        self.teams.insert(id.clone(), Team { name, folder: Some(real), named, key, colour });
        id
    }
    /// The team for a folder: the one that works there, else the one of its project (another clone or worktree
    /// of it), else a new one, called what he called that project's team when that name is free, else as
    /// [`Self::name_for_folder`] says. Its id. Nothing when the folder has no name to give a team.
    pub(super) fn folder_team(&mut self, folder: &str) -> Option<TeamId> {
        if let Some(id) = self.team_at(folder) {
            return Some(id);
        }
        let key = self.disk.project_key(folder);
        if let Some(id) = key.as_ref().and_then(|k| self.team_keyed(k)) {
            let real = self.disk.real(folder);
            self.teams.get_mut(&id)?.folder.get_or_insert(real);
            return Some(id);
        }
        let real_id = TeamId::new(self.disk.real(folder));
        let his = key.as_ref().and_then(|k| self.team_choices.name_of(k)).and_then(|n| TeamName::new(n).ok()).filter(|n| !self.taken_here_by(n.as_str(), Some(&real_id), key.as_ref()) && !self.taken_there(n.as_str(), key.as_ref()));
        if let Some(name) = his {
            return Some(self.new_folder_team(folder, name, true));
        }
        let name = self.name_for_folder(folder)?;
        Some(self.new_folder_team(folder, name, false))
    }
    /// A new team with no folder, called `name`, with `named` when he chose that name. A name a team already
    /// has is refused: a new team is never an old one by another way. Its id.
    pub(super) fn new_team(&mut self, name: &str, named: bool) -> Result<TeamId, String> {
        let name = self.chosen_team(name, None)?;
        let id = TeamId::new(format!("team-{}", config::random_hex(8)));
        let key = Some(TeamKey::named(&name));
        let colour = key.as_ref().and_then(|k| self.team_choices.colour_of(k));
        self.teams.insert(id.clone(), Team { name, folder: None, named, key, colour });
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
    /// A radio said which names his other computers use. A team here whose name a team on a computer before
    /// this one has takes another unless he gave it the name, and an agent here numbered the same as one there
    /// takes the next free number when it is the one that gives way ([`Inner::gives_way`]). Returns whether
    /// anything was renamed.
    pub(super) fn taken_elsewhere(&mut self, taken: airband_core::radio::Taken) -> bool {
        self.elsewhere = taken;
        let clashing_teams: Vec<TeamId> = self.teams.iter().filter(|(_, t)| !t.named && self.taken_there(t.name.as_str(), t.key.as_ref())).map(|(id, _)| id.clone()).collect();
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
        let clashing: Vec<String> = self.sessions.iter().filter(|s| !s.archived && self.gives_way(s)).map(|s| s.agent.id.clone()).collect();
        for id in &clashing {
            let Some(project) = self.find(id).map(|s| s.callsign.project.clone()) else { continue };
            let free = self.next_free(&project, None, &[]);
            self.rename(id, free);
        }
        renamed || !clashing.is_empty()
    }
    /// He chose the colour a team is drawn in, by its id: kept with it, and said in the roster.
    pub(super) fn recolour_team(&mut self, team: &TeamId, colour: u8) -> Result<(), String> {
        let t = self.teams.get_mut(team).ok_or_else(|| Say::TeamGone.said())?;
        if t.colour != Some(colour) {
            t.colour = Some(colour);
            log(format!("the team {} has the color he chose", team_tag(team)));
        }
        Ok(())
    }
    /// The colour he chose for a team, if he chose one.
    pub(super) fn colour_of(&self, id: &TeamId) -> Option<u8> {
        self.teams.get(id).and_then(|t| t.colour)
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
    /// His teams as a start finds them: each keyed by its project as the disk says now, the kept ones settled,
    /// then the configuration's teams (`listed`), then his choices about them.
    pub(super) fn teams_at_start(&mut self, listed: &BTreeMap<String, String>) {
        self.key_teams();
        self.settle_teams();
        self.configure_teams(listed);
        self.follow_choices();
    }
    /// Each team is keyed by its project ([`Team::key`]): one with a folder by what the folder is now (it may have
    /// been given a remote since), one with none, kept from before keys, by the name it has.
    fn key_teams(&mut self) {
        let keys: Vec<(TeamId, Option<TeamKey>)> = self.teams.iter().map(|(id, t)| (id.clone(), match &t.folder {
            Some(folder) => self.disk.project_key(folder).or_else(|| t.key.clone()),
            None => t.key.clone().or_else(|| Some(TeamKey::named(&t.name))),
        })).collect();
        for (id, key) in keys {
            if let Some(t) = self.teams.get_mut(&id) {
                t.key = key;
            }
        }
    }
    /// His choices about his teams, as a radio told them ([`airband_core::radio::TeamChoices`]): kept with what
    /// was kept, the newest for each team and folder counting. Returns whether any agent or team changed.
    pub(super) fn chosen(&mut self, told: airband_core::radio::TeamChoices) -> bool {
        self.team_choices.take(told) && self.follow_choices()
    }
    /// Go by his choices about his teams: each team of a project he named is called that, when no team of
    /// another project has the name; each agent opened in a folder whose agents he put somewhere is moved
    /// there, unless he placed it himself since, and the one he moved whatever he did. Returns whether
    /// anything changed.
    pub(super) fn follow_choices(&mut self) -> bool {
        let mut changed = false;
        let named: Vec<(TeamKey, TeamName)> = self.team_choices.teams.iter().filter_map(|t| Some((t.key.clone(), TeamName::new(t.name.as_deref()?).ok()?))).collect();
        for (key, name) in named {
            let ids: Vec<TeamId> = self.teams.iter().filter(|(_, t)| t.key.as_ref() == Some(&key) && t.name != name).map(|(id, _)| id.clone()).collect();
            for id in ids {
                if self.set_team_name(&id, &name) {
                    if let Some(t) = self.teams.get_mut(&id) {
                        t.named = true;
                    }
                    log(format!("the team {} has the name he gave it", team_tag(&id)));
                    changed = true;
                }
            }
        }
        // each team of a project he chose a colour for is drawn in it
        let coloured: Vec<(TeamKey, u8)> = self.team_choices.teams.iter().filter_map(|t| Some((t.key.clone(), t.colour?))).collect();
        for (key, colour) in coloured {
            for t in self.teams.values_mut().filter(|t| t.key.as_ref() == Some(&key) && t.colour != Some(colour)) {
                t.colour = Some(colour);
                changed = true;
            }
        }
        for m in self.team_choices.moves.clone() {
            changed |= self.follow_move(&m);
        }
        changed
    }
    /// Move the agents here a choice of his is about to the team of its project, made when there is none here.
    fn follow_move(&mut self, m: &airband_core::radio::TeamMove) -> bool {
        let movers: Vec<String> = self
            .sessions
            .iter()
            .filter(|s| m.agent.as_ref().is_some_and(|a| a.as_str() == s.agent.id) || (s.moved != Some(Mover::Him) && s.agent.cwd.as_deref().and_then(|c| self.disk.project_key(c)).as_ref() == Some(&m.from)))
            .filter(|s| self.key_of(&s.team) != Some(&m.to))
            .map(|s| s.agent.id.clone())
            .collect();
        if movers.is_empty() {
            return false;
        }
        let Some(team) = self.team_for_key(&m.to) else {
            log("an agent was not moved where he put it: no name is free for that team here");
            return false;
        };
        let mut moved = false;
        for id in movers {
            moved |= self.move_to(&id, &team, Mover::Him).is_some();
        }
        moved
    }
    /// Where he put the agents opened in this folder, as his choices say: that team here, made when there is
    /// none.
    pub(super) fn chosen_for_folder(&mut self, folder: &str) -> Option<TeamId> {
        let key = self.disk.project_key(folder)?;
        let to = self.team_choices.move_of(&key)?.to.clone();
        self.team_for_key(&to)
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
                    self.park_queue(&id);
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
    pub(in crate::tower) fn team_place(&self, id: &TeamId) -> Option<Place> {
        let team = self.teams.get(id)?;
        let folder = team.live_folder(&self.missing).or_else(|| {
            // A team learned from another computer may only have a project key, even
            // though one of its members is already working in a local checkout.
            let key = team.key.as_ref()?;
            self.sessions.iter().filter(|s| s.team == *id).filter_map(|s| s.agent.cwd.as_deref()).find_map(|cwd| {
                (self.disk.exists(cwd) && self.disk.project_key(cwd).as_ref() == Some(key)).then(|| self.disk.real(cwd))
            })
        })?;
        Some(Place { name: team.name.to_string(), folder })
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

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::radio::{KeyedTeam, TeamChoices};

    /// A throwaway folder standing for where his projects are on one computer.
    fn scratch(name: &str) -> std::path::PathBuf {
        let at = std::env::temp_dir().join(format!("airband-teams-{name}-{}", config::random_hex(6)));
        airband_io::files::make_folder(&at).unwrap();
        airband_io::files::real_path(&at).unwrap()
    }
    /// A clone of a git project at `at`, with this remote.
    fn clone_at(at: &std::path::Path, remote: &str) -> String {
        airband_io::files::make_folder(&at.join(".git")).unwrap();
        airband_io::files::write_atomic(&at.join(".git").join("config"), format!("[remote \"origin\"]\n\turl = {remote}\n")).unwrap();
        at.display().to_string()
    }
    fn folder_at(at: &std::path::Path) -> String {
        airband_io::files::make_folder(at).unwrap();
        at.display().to_string()
    }
    fn agent(id: &str, cwd: &str) -> airband_core::agent::Agent {
        airband_core::agent::Agent { cwd: Some(cwd.into()), ..crate::adapters::agent_with(id, "test") }
    }
    fn roster_keys(inner: &Inner, id: &str) -> (Option<TeamKey>, Option<TeamKey>) {
        let e = inner.roster_entries(&held::Holding::default()).into_iter().find(|e| e.id.as_str() == id).unwrap();
        (e.team_key, e.folder_key)
    }

    /// One project cloned in two places (two of his computers, or a clone and a worktree on one) is one team by
    /// its remote; a folder in no git project is its own, keyed by where it is.
    #[test]
    fn a_team_is_keyed_by_its_projects_remote_else_its_folder() {
        let (laptop, mini) = (scratch("laptop"), scratch("mini"));
        let on_laptop = clone_at(&laptop.join("shop"), "git@github.com:him/shop.git");
        let on_mini = clone_at(&mini.join("code").join("shop-main"), "https://github.com/him/shop");
        let notes = folder_at(&laptop.join("notes"));
        let shop = Some(TeamKey::Remote("github.com/him/shop".into()));

        let mut one = Inner::default();
        one.here = "laptop".into();
        one.check_in(&agent("a", &on_laptop)).unwrap();
        one.check_in(&agent("n", &notes)).unwrap();
        let mut two = Inner::default();
        two.here = "mini".into();
        two.check_in(&agent("b", &on_mini)).unwrap();
        assert_eq!(roster_keys(&one, "a"), (shop.clone(), shop.clone()));
        assert_eq!(roster_keys(&two, "b"), (shop.clone(), shop.clone()), "the same project on another computer has the same key");
        assert!(matches!(roster_keys(&one, "n").0, Some(TeamKey::Folder(_))));
        // a second clone of it on the same computer joins its team, not a team of its own
        let again = clone_at(&laptop.join("shop-teams"), "ssh://git@github.com/him/shop.git");
        one.check_in(&agent("c", &again)).unwrap();
        assert_eq!(one.find("c").unwrap().team, one.find("a").unwrap().team);
        assert_eq!(one.teams.len(), 2);
        let _ = airband_io::files::remove_folder(&laptop);
        let _ = airband_io::files::remove_folder(&mini);
    }

    #[test]
    fn a_shared_project_with_a_local_agent_has_a_place_to_launch() {
        let home = scratch("keyed-launch");
        let folder = clone_at(&home.join("shop"), "https://example.org/company/shop");
        let mut inner = Inner::default();
        let key = inner.disk.project_key(&folder).unwrap();
        let id = inner.team_for_key(&key).unwrap();
        assert!(inner.team_place(&id).is_none());
        inner.check_in(&agent("local", &folder)).unwrap();
        assert_eq!(inner.find("local").unwrap().team, id);
        assert!(inner.team_place(&id).is_some());
        inner.teams.get_mut(&id).unwrap().folder = None;
        assert_eq!(inner.team_place(&id).unwrap().folder, inner.disk.real(&folder));
        let _ = airband_io::files::remove_folder(&home);
    }

    /// Teams kept before keys still open, and a start keys them: a folder's by its folder, one with none by its
    /// name.
    #[test]
    fn teams_kept_before_keys_open_and_are_keyed_at_the_start() {
        let home = scratch("kept");
        let shop = clone_at(&home.join("shop"), "git@github.com:him/shop.git");
        let kept = serde_json::json!({ shop.as_str(): { "name": "shop", "folder": shop, "named": false }, "team-1": { "name": "ideas", "named": true } });
        let mut inner = Inner::default();
        inner.teams = serde_json::from_value(kept).unwrap();
        inner.teams_at_start(&BTreeMap::new());
        assert_eq!(inner.key_of(&TeamId::new(shop.as_str())), Some(&TeamKey::Remote("github.com/him/shop".into())));
        assert_eq!(inner.key_of(&TeamId::new("team-1")), Some(&TeamKey::Named("ideas".into())));
        let _ = airband_io::files::remove_folder(&home);
    }

    /// The later of two computers is told the names the earlier uses. A team of the same project keeps its name,
    /// since it is the same team; one of another project with that name takes another.
    #[test]
    fn a_name_his_other_computer_uses_for_the_same_project_is_not_taken() {
        let mini = scratch("mini");
        let shop = clone_at(&mini.join("shop"), "git@github.com:him/shop.git");
        let mut inner = Inner::default();
        inner.here = "mini".into();
        inner.check_in(&agent("b", &shop)).unwrap();
        let theirs = Callsign { project: "shop".into(), number: "one".into(), named: false, with_team: false };
        let same = KeyedTeam { name: "shop".into(), key: TeamKey::Remote("github.com/him/shop".into()) };
        inner.taken_elsewhere(airband_core::radio::Taken { callsigns: vec![theirs.clone()], teams: vec![same.clone()], ..Default::default() });
        let team = inner.find("b").unwrap().team.clone();
        assert_eq!(inner.team_name(&team), Some("shop"), "the same project is the same team");
        assert_ne!(inner.find("b").unwrap().callsign, theirs, "its agents are still numbered apart");
        // another project called the same on the other computer
        let other = KeyedTeam { name: "shop".into(), key: TeamKey::Remote("github.com/someone/shop".into()) };
        assert!(inner.taken_elsewhere(airband_core::radio::Taken { callsigns: vec![theirs.clone()], teams: vec![other], ..Default::default() }));
        assert_eq!(inner.team_name(&team), Some("mini shop"));
        let _ = airband_io::files::remove_folder(&mini);
    }

    /// His choices, as his phone tells every computer: a team of a project he named is called that; the agents of
    /// a folder he moved one of go where he put it, now and as each comes, but one he placed himself stays; the
    /// one he moved goes whatever he did with it.
    #[test]
    fn his_choices_name_his_teams_and_place_the_agents_of_a_folder_now_and_later() {
        let home = scratch("home");
        let (scratchpad, shop) = (folder_at(&home.join("scratch")), clone_at(&home.join("shop"), "git@github.com:him/shop.git"));
        let mut inner = Inner::default();
        inner.here = "mini".into();
        for (id, at) in [("s1", &scratchpad), ("s2", &scratchpad), ("placed", &scratchpad), ("w", &shop)] {
            inner.check_in(&agent(id, at)).unwrap();
        }
        let first_team = inner.find("s1").unwrap().team.clone();
        let other = inner.new_team("garden", true).unwrap();
        inner.move_to("placed", &other, Mover::Him);
        inner.move_to("s1", &other, Mover::Him);
        let (from, shop_key) = (inner.disk.project_key(&scratchpad).unwrap(), TeamKey::Remote("github.com/him/shop".into()));
        let ideas = TeamKey::Named("ideas".into());

        let mut told = TeamChoices::default();
        told.name(shop_key.clone(), "storefront".into(), 10);
        told.name(ideas.clone(), "big ideas".into(), 10);
        told.moved(from.clone(), ideas.clone(), Some(AgentId::new("s1")), 11);
        assert!(inner.chosen(told.clone()));
        let w_team = inner.find("w").unwrap().team.clone();
        assert_eq!(inner.team_name(&w_team), Some("storefront"), "the team of the project he named is called that");
        let to = inner.find("s1").unwrap().team.clone();
        assert_eq!((inner.team_name(&to), inner.key_of(&to)), (Some("big ideas"), Some(&ideas)), "made here for the project he put it in, though he had placed it before");
        assert_eq!(inner.find("s2").unwrap().team, to, "the other agents of that folder go too");
        assert_eq!(inner.find("placed").unwrap().team, other, "one he placed himself stays");
        assert_eq!(inner.find("s2").unwrap().moved, Some(Mover::Him), "and the tower's model leaves them where he put them");
        // told again, by the same phone or another: nothing changes
        assert!(!inner.chosen(told));
        // an agent opened there later lands in that team
        inner.check_in(&agent("later", &scratchpad)).unwrap();
        assert_eq!(inner.find("later").unwrap().team, to);
        // an older choice for that folder, told late, changes nothing
        let mut late = TeamChoices::default();
        late.moved(from, shop_key, None, 5);
        assert!(!inner.chosen(late));
        assert_eq!(inner.find("later").unwrap().team, to);
        assert_ne!(first_team, to);
        let _ = airband_io::files::remove_folder(&home);
    }
}
