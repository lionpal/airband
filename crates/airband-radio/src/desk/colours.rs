//! Each room's colour (a team on one computer, by its id), chosen here, on the phone, across every paired computer: two teams he can see at once are
//! not given the same colour by two computers that each chose alone. A team keeps its colour from then on, kept
//! in `colours.json` in the app's folder, so a notification shows it in the colour the chat does.
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Colours {
    /// `colours.json`: nowhere for a desk that keeps nothing (a test). Its `opened` is what he is to be told
    /// about it when the desk opens: it could not be read.
    pub(crate) file: crate::kept::File<ByTeam>,
    /// How many colours the host draws teams with ([`HostDevice::team_colours`]).
    count: u8,
    by_team: ByTeam,
    /// The rooms seen since the app opened: a new one is given the colour the fewest of these have. Rooms kept
    /// from before that are not seen again (a team gone, a computer paired again) count for nothing.
    seen: std::collections::BTreeSet<String>,
}

/// What `colours.json` holds (`airband.kept.colours/1`): each room's colour. Version 0, from before versions, was
/// the map alone.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct ByTeam {
    colours: BTreeMap<String, u8>,
}
impl airband_core::schema::Versioned for ByTeam {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.colours", oldest: 0, newest: 1 };
}
impl airband_io::kept::Keepable for ByTeam {
    fn older(_: u32, kept: serde_json::Value) -> serde_json::Result<Self> {
        Ok(ByTeam { colours: serde_json::from_value(kept)? })
    }
}

/// What this file holds, for him when it could not be read.
pub(crate) const COLOURS_WHAT: &str = "Team colours";
impl Colours {
    pub(crate) fn open(dir: &str, count: u8) -> Colours {
        let (by_team, file) = crate::kept::File::open(dir, "colours.json", COLOURS_WHAT, "Team colours may change when the app opens again.");
        Colours { file, count, by_team, seen: Default::default() }
    }
    /// Teams seen in a computer's chat: one seen for the first time is given the colour the fewest teams on
    /// his screen have, the lowest of those when several tie. The save, when any was given one.
    pub(crate) fn see(&mut self, teams: impl IntoIterator<Item = String>) -> Option<crate::kept::Save> {
        self.again();
        let mut changed = false;
        for team in teams {
            if team.is_empty() {
                continue;
            }
            self.seen.insert(team.clone());
            if self.by_team.colours.contains_key(&team) {
                continue;
            }
            let on_screen = |c: &u8| self.seen.iter().filter(|t| self.by_team.colours.get(*t) == Some(c)).count();
            // a host with no colours gives none
            let Some(next) = (0..self.count).min_by_key(on_screen) else { continue };
            self.by_team.colours.insert(team, next);
            changed = true;
        }
        changed.then(|| self.file.save(&self.by_team))
    }
    /// Rooms that were others before (`(room, was)`: a project's room, and the id its team's room had on one
    /// computer before teams were keyed). A room with no colour yet takes the one it had; the old id then has
    /// the room's colour, so a notification naming it shows the colour the chat does. The save, when any changed.
    pub(crate) fn alias(&mut self, rooms: &[(String, String)]) -> Option<crate::kept::Save> {
        self.again();
        let mut changed = false;
        for (room, was) in rooms {
            let colours = &mut self.by_team.colours;
            if let (None, Some(c)) = (colours.get(room), colours.get(was).copied()) {
                colours.insert(room.clone(), c);
                changed = true;
            }
            if let Some(c) = colours.get(room).copied()
                && colours.get(was) != Some(&c)
            {
                colours.insert(was.clone(), c);
                changed = true;
            }
        }
        changed.then(|| self.file.save(&self.by_team))
    }
    /// Let go of the colour of every room not in `rooms`: what every paired computer has now, once each has
    /// answered, so the file holds only teams that are still there. The save, when any was let go.
    pub(crate) fn keep_only(&mut self, rooms: &std::collections::BTreeSet<String>) -> Option<crate::kept::Save> {
        self.again();
        let before = self.by_team.colours.len();
        self.by_team.colours.retain(|room, _| rooms.contains(room));
        (self.by_team.colours.len() != before).then(|| self.file.save(&self.by_team))
    }
    /// Let go of the colours of these rooms. The save, when any was let go.
    pub(crate) fn let_go(&mut self, rooms: &HashSet<String>) -> Option<crate::kept::Save> {
        let kept = self.by_team.colours.keys().filter(|r| !rooms.contains(*r)).cloned().collect();
        self.seen.retain(|r| !rooms.contains(r));
        self.keep_only(&kept)
    }
    /// The file could not be read when the app opened: once it can be, what it holds is taken
    /// ([`crate::kept::Rejoin`]).
    fn again(&mut self) {
        self.file.again(&mut self.by_team);
    }
    /// He chose a room's colour: it has that one from now on, over the one it was given, and so does each id
    /// it had before (`was`), for a notification naming one. A colour the host does not have changes nothing.
    /// The save, when it changed.
    pub(crate) fn choose(&mut self, room: &str, was: &[String], colour: u8) -> Option<crate::kept::Save> {
        self.again();
        if colour >= self.count {
            return None;
        }
        let mut changed = false;
        for r in std::iter::once(room).chain(was.iter().map(String::as_str)) {
            changed |= self.by_team.colours.insert(r.to_string(), colour) != Some(colour);
        }
        changed.then(|| self.file.save(&self.by_team))
    }
    /// How many colours the host draws teams with.
    pub(crate) fn count(&self) -> u8 {
        self.count
    }
    /// A room's colour: its place in the host's list of team colours. Nothing for one not seen yet.
    pub(crate) fn of(&self, room: &str) -> Option<u8> {
        self.by_team.colours.get(room).copied()
    }
    pub(crate) fn all(&self) -> HashMap<String, u8> {
        self.by_team.colours.iter().map(|(t, c)| (t.clone(), *c)).collect()
    }
}

impl crate::kept::Rejoin for ByTeam {
    /// A colour the file holds stays; one given since is kept where it has none.
    fn rejoin(&mut self, since: Self) {
        for (room, colour) in since.colours {
            self.colours.entry(room).or_insert(colour);
        }
    }
}
