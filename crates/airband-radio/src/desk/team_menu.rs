//! The menu on the chip of the team he is looking at: Rename, its colour (each of the host's team colours, the one
//! it has checked), and a new agent in it. What it holds is decided here; the host only draws [`DeskTeamMenu`].
//! A team's colour is his choice from then on: kept by its computer with the team, as its name is, so every
//! device of his draws it the same, and on this device with the colours it gave ([`super::colours`]), which is
//! what everything drawn in it reads (its chips, its badges, a peer's line, the car, a notification).
use super::*;

/// The menu for one team.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskTeamMenu {
    /// The team, by its room ([`DeskRoom::id`]).
    pub room: String,
    pub items: Vec<DeskTeamMenuItem>,
}

/// One line of the menu, in the order shown.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DeskTeamMenuItem {
    /// Call it something else ([`Desk::rename_team`]), asked in a box holding the name it has.
    Rename,
    /// Draw it in another of the host's team colours ([`Desk::recolour_team`]). Kept on the device, so there
    /// while its computer is away too.
    Colour { choices: Vec<DeskTeamColour> },
    /// View and edit this team's org structure, roles, and allowed communication channels.
    Org,
    /// Start a new agent in it, where its others run.
    NewAgent,
}

/// One live agent in a team, offered as a quick-pick chip in the team's Org & Comms editor.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskOrgCandidate {
    /// Short name within the team (what org rules match against, e.g. "production lead").
    pub name: String,
    pub callsign: String,
    pub badge: String,
    pub reports_to: Option<String>,
}

/// A shared role and communication group in a team's org.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskOrgGroup {
    pub name: String,
    pub role: String,
    pub reports_to: Option<String>,
    pub can_talk_to: Vec<String>,
    pub can_ping_user: bool,
}

/// An explicit per-agent entry in a team's org.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskOrgAgent {
    pub name: String,
    pub role: String,
    pub group: Option<String>,
    pub reports_to: Option<String>,
    pub can_talk_to: Vec<String>,
    pub can_ping_user: Option<bool>,
}

/// Full org and communication config for one team, plus the team's live agents for quick picking.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskTeamOrg {
    pub team: String,
    pub default_group: Option<String>,
    pub groups: Vec<DeskOrgGroup>,
    pub agents: Vec<DeskOrgAgent>,
    pub known_agents: Vec<DeskOrgCandidate>,
}

impl From<airband_core::org::OrgGroup> for DeskOrgGroup {
    fn from(g: airband_core::org::OrgGroup) -> Self {
        Self { name: g.name, role: g.role, reports_to: g.reports_to, can_talk_to: g.can_talk_to, can_ping_user: g.can_ping_user }
    }
}
impl From<DeskOrgGroup> for airband_core::org::OrgGroup {
    fn from(g: DeskOrgGroup) -> Self {
        Self { name: g.name, role: g.role, reports_to: g.reports_to, can_talk_to: g.can_talk_to, can_ping_user: g.can_ping_user }
    }
}
impl From<airband_core::org::OrgAgent> for DeskOrgAgent {
    fn from(a: airband_core::org::OrgAgent) -> Self {
        Self { name: a.name, role: a.role, group: a.group, reports_to: a.reports_to, can_talk_to: a.can_talk_to, can_ping_user: a.can_ping_user }
    }
}
impl From<DeskOrgAgent> for airband_core::org::OrgAgent {
    fn from(a: DeskOrgAgent) -> Self {
        Self { name: a.name, role: a.role, group: a.group, reports_to: a.reports_to, can_talk_to: a.can_talk_to, can_ping_user: a.can_ping_user }
    }
}

/// One of the host's team colours, by its place in the host's list.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskTeamColour {
    pub place: u8,
    /// The team has it now.
    pub chosen: bool,
}

/// The menu for `room`, with `count` team colours to pick from and the one it has now.
pub(super) fn menu(room: &str, colour: Option<u8>, count: u8, online: bool) -> DeskTeamMenu {
    let mut items = Vec::new();
    if online {
        items.push(DeskTeamMenuItem::Rename);
    }
    if count > 0 {
        items.push(DeskTeamMenuItem::Colour { choices: (0..count).map(|place| DeskTeamColour { place, chosen: colour == Some(place) }).collect() });
    }
    if online {
        items.push(DeskTeamMenuItem::Org);
        items.push(DeskTeamMenuItem::NewAgent);
    }
    DeskTeamMenu { room: room.to_string(), items }
}

impl State {
    /// The menu for the team he is looking at, when he is looking at it and not one of its agents alone.
    pub(super) fn team_menu(&self, rooms: &[DeskRoom]) -> Option<DeskTeamMenu> {
        if self.focus.agent.is_some() {
            return None;
        }
        let room = rooms.iter().find(|r| Some(&r.id) == self.focus.room.as_ref())?;
        let online = self.computers.iter().any(|c| c.online && c.agents.iter().any(|a| a.room == room.id));
        Some(menu(&room.id, self.colours.of(&room.id), self.colours.count(), online))
    }
    /// The ids a room had before teams were keyed, on each computer: they show the room's colour.
    pub(super) fn was(&self, room: &str) -> Vec<String> {
        self.computers.iter().flat_map(|c| c.agents.iter().filter(|a| a.room == room && a.team_key.is_some()).map(|a| c.own_room(&a.team))).collect()
    }
}

#[uniffi::export]
impl Desk {
    /// Draw one of his teams in another colour: `room` is its room on his screen ([`DeskRoom::id`]), `colour` a
    /// place in the host's list of team colours. Drawn so on this device at once, for everything drawn in it,
    /// and kept by its computer with the team, so every device of his draws it the same; a team of a project his
    /// other computers have too is that colour on every one of them, each told now or when it is reached. A
    /// computer older than team colours keeps none: this device still draws it so. Fails for a team no agent is
    /// in, or a colour the host does not have. Blocks: call it off the main thread.
    pub fn recolour_team(&self, room: String, colour: u8) -> Result<(), RadioError> {
        let (lost, (radio, team, _), key) = {
            let mut state = self.shared.state.lock().unwrap();
            let there = state.room(&room).ok_or(crate::choices::told(NO_TEAM))?;
            if colour >= state.colours.count() {
                return Err(crate::choices::told(NO_COLOUR));
            }
            let key = state.computers.iter().flat_map(|c| c.agents.iter()).find(|a| a.room == room).and_then(|a| a.team_key.clone());
            let was = state.was(&room);
            let save = state.colours.choose(&room, &was, colour);
            // shown as its computers will have it, so the next look at a feed does not take it back
            for a in state.computers_mut().flat_map(|c| c.agents.iter_mut()).filter(|a| a.room == room) {
                a.team_colour = Some(colour);
            }
            // the chat's lines carry their agents' colours
            state.changed();
            (save, there, key)
        };
        if let Some(lost) = lost.and_then(|s| s.write(self.shared.chooser.kind())) {
            self.shared.host.note(lost, crate::NoteLevel::Error);
        }
        self.shared.host.changed();
        if let Some(key) = key {
            self.want(|i| i.want_team_colour(key, colour));
        }
        // its own computer keeps it with the team; one away or older than team colours does not, and this device
        // draws it so all the same: nothing he is told would change what he sees
        radio.recolour_team(team, colour).ok();
        Ok(())
    }

    /// Read the org and communication policy for the team `room`, along with its live agents. Blocks: call off the main thread.
    pub fn team_org(&self, room: String) -> Result<DeskTeamOrg, RadioError> {
        let (radio, team_name, known_agents) = {
            let state = self.shared.state.lock().unwrap();
            let (radio, _, _) = state.room(&room).ok_or(crate::choices::told(NO_TEAM))?;
            let team_name = state
                .computers
                .iter()
                .flat_map(|c| c.agents.iter())
                .find(|a| a.room == room)
                .map(|a| a.group.clone())
                .ok_or(crate::choices::told(NO_TEAM))?;
            let mut known: Vec<DeskOrgCandidate> = Vec::new();
            for a in state.computers.iter().flat_map(|c| c.agents.iter()).filter(|a| a.room == room && !a.archived && !a.hidden) {
                let short = a.defined_as.clone().unwrap_or_else(|| {
                    if a.number.trim().is_empty() { a.callsign.clone() } else { a.number.clone() }
                });
                if !known.iter().any(|k| k.name.eq_ignore_ascii_case(&short)) {
                    known.push(DeskOrgCandidate {
                        name: short,
                        callsign: a.callsign.clone(),
                        badge: a.badge.clone(),
                        reports_to: a.reports_to.clone(),
                    });
                }
            }
            known.sort_by_key(|k| k.name.to_lowercase());
            (radio, team_name, known)
        };
        let org = radio.team_org(team_name)?;
        Ok(DeskTeamOrg {
            team: org.team,
            default_group: org.default_group,
            groups: org.groups.into_iter().map(Into::into).collect(),
            agents: org.agents.into_iter().map(Into::into).collect(),
            known_agents,
        })
    }

    /// Save the org and communication policy for the team `room`. Blocks: call off the main thread.
    pub fn save_team_org(&self, room: String, org: DeskTeamOrg) -> Result<(), RadioError> {
        let (radio, team_name) = {
            let state = self.shared.state.lock().unwrap();
            let (radio, _, _) = state.room(&room).ok_or(crate::choices::told(NO_TEAM))?;
            let team_name = state
                .computers
                .iter()
                .flat_map(|c| c.agents.iter())
                .find(|a| a.room == room)
                .map(|a| a.group.clone())
                .unwrap_or_else(|| org.team.clone());
            (radio, team_name)
        };
        let wire = airband_core::org::TeamOrg {
            team: team_name,
            default_group: org.default_group,
            groups: org.groups.into_iter().map(Into::into).collect(),
            agents: org.agents.into_iter().map(Into::into).collect(),
        };
        radio.save_team_org(wire)
    }
}

/// A colour the host does not draw teams with.
const NO_COLOUR: &str = "That color is not one of the team colors.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_teams_menu_is_rename_its_colours_with_its_own_checked_and_a_new_agent() {
        let m = menu("mini//w/shop", Some(2), 4, true);
        let [DeskTeamMenuItem::Rename, DeskTeamMenuItem::Colour { choices }, DeskTeamMenuItem::Org, DeskTeamMenuItem::NewAgent] = m.items.as_slice() else { panic!("{:?}", m.items) };
        assert_eq!(choices.iter().map(|c| (c.place, c.chosen)).collect::<Vec<_>>(), [(0, false), (1, false), (2, true), (3, false)]);
        // while its computer is away only its colour can be chosen: that is kept here
        assert!(matches!(menu("mini//w/shop", None, 4, false).items.as_slice(), [DeskTeamMenuItem::Colour { choices }] if choices.iter().all(|c| !c.chosen)));
        // a host with no team colours offers none
        assert!(matches!(menu("mini//w/shop", None, 0, true).items.as_slice(), [DeskTeamMenuItem::Rename, DeskTeamMenuItem::Org, DeskTeamMenuItem::NewAgent]));
    }
}
