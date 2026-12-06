//! The menu on the chip of the team he is looking at: Rename, its colour (each of the host's team colours, the one
//! it has checked), and a new agent in it. What it holds is decided here; the host only draws [`DeskTeamMenu`].
//! A team's colour is his choice from then on, kept with the colours the phone gave ([`super::colours`]), so
//! everything drawn in it (its chips, its badges, a peer's line, the car, a notification) has the one he chose.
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
    /// Start a new agent in it, where its others run.
    NewAgent,
}

/// One of the host's team colours, by its place in the host's list.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskTeamColour {
    pub place: u8,
    /// The team has it now.
    pub chosen: bool,
}

/// The menu for `room`, with `count` team colours to pick from and the one it has now.
fn menu(room: &str, colour: Option<u8>, count: u8, online: bool) -> DeskTeamMenu {
    let mut items = Vec::new();
    if online {
        items.push(DeskTeamMenuItem::Rename);
    }
    if count > 0 {
        items.push(DeskTeamMenuItem::Colour { choices: (0..count).map(|place| DeskTeamColour { place, chosen: colour == Some(place) }).collect() });
    }
    if online {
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
    fn was(&self, room: &str) -> Vec<String> {
        self.computers.iter().flat_map(|c| c.agents.iter().filter(|a| a.room == room && a.team_key.is_some()).map(|a| c.own_room(&a.team))).collect()
    }
}

#[uniffi::export]
impl Desk {
    /// Draw one of his teams in another colour: `room` is its room on his screen ([`DeskRoom::id`]), `colour` a
    /// place in the host's list of team colours. Kept on this device, over the colour it was given, for
    /// everything drawn in it. Fails for a team no agent is in, or a colour the host does not have.
    pub fn recolour_team(&self, room: String, colour: u8) -> Result<(), RadioError> {
        let lost = {
            let mut state = self.shared.state.lock().unwrap();
            if state.room(&room).is_none() {
                return Err(crate::choices::told(NO_TEAM));
            }
            if colour >= state.colours.count() {
                return Err(crate::choices::told(NO_COLOUR));
            }
            let was = state.was(&room);
            let save = state.colours.choose(&room, &was, colour);
            // the chat's lines carry their agents' colours
            state.changed();
            save
        };
        if let Some(lost) = lost.and_then(|s| s.write(self.shared.chooser.kind())) {
            self.shared.host.note(lost);
        }
        self.shared.host.changed();
        Ok(())
    }
}

/// A colour the host does not draw teams with.
const NO_COLOUR: &str = "That colour is not one of the team colours.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_teams_menu_is_rename_its_colours_with_its_own_checked_and_a_new_agent() {
        let m = menu("mini//w/shop", Some(2), 4, true);
        let [DeskTeamMenuItem::Rename, DeskTeamMenuItem::Colour { choices }, DeskTeamMenuItem::NewAgent] = m.items.as_slice() else { panic!("{:?}", m.items) };
        assert_eq!(choices.iter().map(|c| (c.place, c.chosen)).collect::<Vec<_>>(), [(0, false), (1, false), (2, true), (3, false)]);
        // while its computer is away only its colour can be chosen: that is kept here
        assert!(matches!(menu("mini//w/shop", None, 4, false).items.as_slice(), [DeskTeamMenuItem::Colour { choices }] if choices.iter().all(|c| !c.chosen)));
        // a host with no team colours offers none
        assert!(matches!(menu("mini//w/shop", None, 0, true).items.as_slice(), [DeskTeamMenuItem::Rename, DeskTeamMenuItem::NewAgent]));
    }
}
