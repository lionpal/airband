//! A team's menu for any team in the list, and what its colours are called ([`super::super::team_menus`]).
use super::*;

#[test]
fn any_teams_menu_is_the_one_its_own_chip_has_with_its_colour_checked() {
    let mut state = State { computers: vec![station("studio", 1, &[("shop 1", "shop"), ("garden 1", "garden")], Vec::new())], ..State::default() };
    state.colours = super::super::colours::Colours::open("", 6);
    let desk = desk_of(state);
    let rooms = looked(&desk, None, None).rooms;
    let shop = rooms.iter().find(|r| r.name == "shop").unwrap().clone();
    // looking at everyone: the view has no team's menu, and each team's row still has its own
    let menu = desk.team_menu_for(shop.id.clone()).unwrap();
    assert_eq!(Some(&menu), looked(&desk, Some(shop.id.clone()), None).team_menu.as_ref(), "the same as its chip's");
    let [DeskTeamMenuItem::Rename, DeskTeamMenuItem::Colour { choices }, DeskTeamMenuItem::Org, DeskTeamMenuItem::NewAgent] = menu.items.as_slice() else { panic!("{:?}", menu.items) };
    assert_eq!(choices.len(), 6);
    // the colour he chooses for it is the one checked
    desk.recolour_team(shop.id.clone(), 2).unwrap();
    let menu = desk.team_menu_for(shop.id.clone()).unwrap();
    assert!(matches!(menu.items.as_slice(), [_, DeskTeamMenuItem::Colour { choices }, _, _] if choices.iter().filter(|c| c.chosen).map(|c| c.place).eq([2])));
    // a team no agent is in has none
    assert!(desk.team_menu_for("nowhere".into()).is_none());
}

#[test]
fn each_team_colour_has_a_name_in_the_order_the_colours_are_given() {
    let names: Vec<String> = (0..colours().teams.len() as u8).map(team_colour_name).collect();
    assert_eq!(names, ["Blue", "Orange", "Violet", "Magenta", "Amber", "Green"]);
}
