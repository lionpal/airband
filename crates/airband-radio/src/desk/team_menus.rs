//! A team's menu wherever a host draws one, and what each team colour is called. The menu on the chip of the team
//! he is looking at is the view's ([`DeskView::team_menu`]); a desktop also lists every team down its side, and a
//! right-click on one opens the same menu for that team. The colours are named here so the menu's choices are
//! said alike in every app, and to a screen reader.
use super::team_menu::menu;
use super::*;

/// What each team colour is called, in the order [`colours`] gives them.
const NAMES: [&str; 6] = ["Blue", "Orange", "Violet", "Magenta", "Amber", "Green"];

/// What the team colour at `place` in the host's list is called: "Blue", "Orange", and so on.
#[uniffi::export]
pub fn team_colour_name(place: u8) -> String {
    NAMES[usize::from(place) % NAMES.len()].to_string()
}

#[uniffi::export]
impl Desk {
    /// The menu for one team, by its room ([`DeskRoom::id`]), whether or not he is looking at it: the same as
    /// [`DeskView::team_menu`] gives for the one he is. Nothing for a team no agent is in.
    pub fn team_menu_for(&self, room: String) -> Option<DeskTeamMenu> {
        let state = self.shared.state.lock().unwrap();
        state.room(&room)?;
        let online = state.computers.iter().any(|c| c.online && c.agents.iter().any(|a| a.room == room));
        Some(menu(&room, state.colours.of(&room), state.colours.count(), online))
    }
}
