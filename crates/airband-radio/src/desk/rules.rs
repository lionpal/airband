//! Small answers the app asks of the core, so it follows the same rules as his computer: what a team he names
//! would be called, whether a link pairs, and the words on the buttons that answer a request for leave.

/// What a team he names this way would be called: the computer names it by the same rule
/// (`TeamName::new`). Empty when the words make no name it would take.
#[uniffi::export]
pub fn team_name(written: String) -> String {
    airband_core::routing::TeamName::new(&written).map(airband_core::routing::TeamName::into_string).unwrap_or_default()
}


/// How airband is put on a computer and started, as the site says it (`site/install.json`): the one place the
/// app's first run and the site take it from.
#[derive(serde::Deserialize)]
struct Install {
    start: String,
    start_without_relay: String,
    /// The same on Windows, in PowerShell.
    windows: String,
    windows_without_relay: String,
}

/// What to paste in a terminal on his computer to put airband there and start it: in PowerShell when `windows`.
/// With `relay` false, it is set up to be reached with no relay between.
#[uniffi::export]
pub fn install_command(relay: bool, windows: bool) -> String {
    let i: Install = serde_json::from_str(include_str!("../../../../site/install.json")).expect("the install file is part of this build, and reads");
    match (windows, relay) {
        (false, true) => i.start,
        (false, false) => i.start_without_relay,
        (true, true) => i.windows,
        (true, false) => i.windows_without_relay,
    }
}

/// Is this a pairing link a computer gave (`airband pair`)? Read by the one parser that pairs with it.
#[uniffi::export]
pub fn is_pairing_link(link: String) -> bool {
    airband_core::pairing::Pairing::parse(link.trim()).is_ok()
}

/// Is this a code another of his devices shows, to add a device from one he already has (`airband.join`)? Only
/// its start is read: what it says is the core's to check when it is scanned or pasted.
#[uniffi::export]
pub fn is_join_code(text: String) -> bool {
    airband_core::join::is_code(&text)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_team_name_the_computer_would_refuse_is_no_name() {
        assert_eq!(super::team_name("Shop front".into()), "shop front");
        assert_eq!(super::team_name("a name far longer than any team may have".into()), "");
    }

    #[test]
    fn the_install_command_is_the_one_the_site_gives() {
        let site = include_str!("../../../../site/index.html");
        let command = super::install_command(true, false);
        assert!(site.contains(&command.replace('&', "&amp;")) || site.contains(&command), "{command}");
        // Windows' two are the ones its script says it is run with
        let script = include_str!("../../../../site/install.ps1");
        for relay in [true, false] {
            let command = super::install_command(relay, true);
            // line by line: a Windows checkout ends its lines with \r\n
            assert!(script.lines().any(|line| line == format!("#   {command}")), "{command}");
        }
    }
}
