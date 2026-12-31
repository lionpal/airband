//! What an agent's terminal shows, for a menu its tool put up that no hook tells of (a choice after a usage
//! limit, a question about the account it is signed in to): read off the screen, so he can be shown it and
//! answer it on his phone, and answered there by moving to his choice and pressing Enter.
//!
//! A screen is reached two ways: a tmux pane the agent said it is in (`Deliver::Keys`), and on Windows the
//! console of the agent's process, which a helper attaches to (`airband screen`): the tower never attaches to a
//! console itself, as a process has at most one. A terminal app on a Mac is never read: that would make macOS
//! ask him about it.
use airband_core::agent::{Agent, Deliver};

/// A menu on a screen: what it asks, its choices in order, and which of them is picked now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Menu {
    pub(crate) question: String,
    pub(crate) options: Vec<String>,
    pub(crate) at: usize,
}

/// How many lines a menu's choices may be spread over (a choice can have a line under it saying more), and the
/// most choices one has.
const MENU_LINES: usize = 16;
const MOST: usize = 9;

/// A line as its words: without the box a tool draws around a dialog, and without spaces at either end.
fn bare(line: &str) -> &str {
    line.trim_matches(|c: char| c.is_whitespace() || "│┃║|╭╮╰╯─━".contains(c))
}

/// A choice in a menu: its number, its words, and whether it is the one picked now (marked by a pointer).
fn choice(line: &str) -> Option<(usize, String, bool)> {
    let line = bare(line);
    let (picked, rest) = match line.strip_prefix(['❯', '>', '›', '▶', '→']) {
        Some(rest) => (true, rest.trim_start()),
        None => (false, line),
    };
    let digits = rest.find(|c: char| !c.is_ascii_digit()).filter(|&n| n > 0)?;
    let n: usize = rest[..digits].parse().ok()?;
    let words = rest[digits..].strip_prefix(['.', ')'])?.trim();
    (!words.is_empty()).then(|| (n, words.to_string(), picked))
}

/// The last menu on these lines: choices numbered 1, 2, ... in order, two at least, exactly one of them marked by
/// a pointer, with the line above the first as what it asks. None when there is none. A numbered list in what an
/// agent wrote has no pointer, so it is never taken for a menu; nor is a menu with more choices than are read
/// ([`MOST`]), whose pointer could be on one not read.
pub(crate) fn menu_in(lines: &[String]) -> Option<Menu> {
    let firsts: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| choice(l).is_some_and(|(n, _, _)| n == 1)).map(|(i, _)| i).collect();
    for &first in firsts.iter().rev() {
        let (mut options, mut pointed, mut more) = (Vec::new(), Vec::new(), false);
        for line in lines.iter().skip(first).take(MENU_LINES) {
            match choice(line) {
                Some((n, words, picked)) if n == options.len() + 1 && options.len() < MOST => {
                    if picked {
                        pointed.push(options.len());
                    }
                    options.push(words);
                }
                Some((n, _, _)) if n == options.len() + 1 => {
                    more = true;
                    break;
                }
                // a line under a choice that says more of it, or space between them
                Some(_) => break,
                None => {}
            }
        }
        let [at] = pointed[..] else { continue };
        if options.len() < 2 || more {
            continue;
        }
        let question = lines[..first].iter().rev().map(|l| bare(l)).find(|l| !l.is_empty()).unwrap_or_default().to_string();
        return Some(Menu { question, options, at });
    }
    None
}

/// Where an agent's screen can be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Screen {
    Tmux(String),
    /// The console of this process, on Windows.
    Console(u32),
}

/// The screen of an agent that can be read: the tmux pane it said it is in, or on Windows its process's console.
pub(crate) fn of(agent: &Agent) -> Option<Screen> {
    match &agent.deliver {
        Some(Deliver::Keys { terminal, pane }) if terminal == "tmux" => Some(Screen::Tmux(pane.clone())),
        Some(Deliver::Held) => None,
        _ if cfg!(windows) => agent.pid.map(Screen::Console),
        _ => None,
    }
}

/// The menu on an agent's screen: nothing when it has no screen that can be read or none is on it, and why
/// when its screen could not be read.
pub(crate) fn menu_of(agent: &Agent) -> Result<Option<Menu>, String> {
    let Some(screen) = of(agent) else { return Ok(None) };
    read(&screen).map(|lines| menu_in(&lines))
}

/// The lines a screen shows now.
pub(crate) fn read(screen: &Screen) -> Result<Vec<String>, String> {
    let out = match screen {
        Screen::Tmux(pane) => airband_io::child::command("tmux").args(["capture-pane", "-p", "-t", pane]).output(),
        Screen::Console(pid) => helper().args(["read", &pid.to_string()]).output(),
    }
    .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("reading it stopped with an error ({})", out.status));
    }
    Ok(String::from_utf8_lossy(&out.stdout).lines().map(str::to_string).collect())
}

/// Where the pointer is now in the menu he was shown, when these lines still show it: the same question and the
/// same choices in the same order, as the last menu on them. None when the screen has moved on: the menu answered
/// at the computer, another one put up in its place, or none at all.
pub(crate) fn still_shows(shown: &Menu, lines: &[String]) -> Option<usize> {
    menu_in(lines).filter(|now| now.question == shown.question && now.options == shown.options).map(|now| now.at)
}

/// How long the pointer is waited for to show on his choice after the arrows are pressed, in looks a tenth of a
/// second apart.
const POINTER_LOOKS: usize = 30;

/// His choice `to` in the menu he was shown, made on the screen if it still shows that menu: read again first, the
/// pointer moved from where it is now, and Enter pressed only once the screen shows the pointer on his choice. False,
/// with no Enter pressed, when the screen has moved on ([`still_shows`]); Err, with no Enter pressed, when the
/// pointer never showed on his choice (a tool that does not take the arrows as they were pressed).
pub(crate) fn pick_if_shown(screen: &Screen, shown: &Menu, to: usize) -> Result<bool, String> {
    let Some(at) = still_shows(shown, &read(screen)?) else { return Ok(false) };
    if at != to {
        let (key, times) = if to > at { ("Down", to - at) } else { ("Up", at - to) };
        press(screen, key, times)?;
        let mut on = false;
        for _ in 0..POINTER_LOOKS {
            std::thread::sleep(std::time::Duration::from_millis(100));
            match still_shows(shown, &read(screen)?) {
                Some(now) if now == to => {
                    on = true;
                    break;
                }
                Some(_) => {}
                None => return Ok(false),
            }
        }
        if !on {
            return Err("the pointer did not move to the choice picked, so Enter was not pressed".into());
        }
    }
    press(screen, "Enter", 1).map(|()| true)
}

/// Press a key (`Up`, `Down` or `Enter`) so many times on a screen.
pub(crate) fn press(screen: &Screen, key: &str, times: usize) -> Result<(), String> {
    let status = match screen {
        Screen::Tmux(pane) => {
            let mut keys = vec!["send-keys".to_string(), "-t".into(), pane.clone()];
            keys.extend(std::iter::repeat_n(key.to_string(), times));
            airband_io::child::command("tmux").args(&keys).status()
        }
        Screen::Console(pid) => helper().args(["press", &pid.to_string(), key, &times.to_string()]).status(),
    }
    .map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("pressing the keys stopped with an error ({status})")) }
}

/// How a tool's chat input looks in a terminal when it is open and empty, as its row says
/// (`airband_core::catalog::ToolKey::TerminalInput`).
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct Input {
    /// The start of its last line while its input is open.
    ready: Vec<String>,
    /// What its input shows with nothing typed in it.
    empty: Vec<String>,
}

/// What this tool's row says its chat input looks like. Nothing when it says nothing, or what it says does not
/// read: then nothing is typed.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn input_of(tool: &str) -> Option<Input> {
    serde_json::from_value(crate::adapters::tool_row(tool)?.said(airband_core::catalog::ToolKey::TerminalInput)?.clone()).ok()
}

/// Whether these lines show the tool's chat input open with nothing typed in it: its last line one its row says
/// it shows while open, between two rules of `─`, with the input's line between them empty or showing what the
/// row says an empty one shows. Errors describe the input without including anything typed there.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn input_open(lines: &[String], input: &Input) -> Result<(), String> {
    let footer = lines.iter().rposition(|l| !l.trim().is_empty()).ok_or(INPUT_CLOSED)?;
    let rule = |line: &String| {
        let line = line.trim();
        line.chars().count() >= 9 && line.chars().all(|c| c == '\u{2500}')
    };
    let status = lines[footer].trim_start();
    if !input.ready.iter().any(|r| status.starts_with(r.as_str())) || footer < 3 || !rule(&lines[footer - 1]) || !rule(&lines[footer - 3]) {
        return Err(INPUT_CLOSED.into());
    }
    let typed = lines[footer - 2].trim().strip_prefix('>').map(str::trim).ok_or(INPUT_CLOSED)?;
    if !typed.is_empty() && !input.empty.iter().any(|e| e == typed) {
        return Err(INPUT_OCCUPIED.into());
    }
    Ok(())
}

const INPUT_CLOSED: &str = "its chat input is not open";
const INPUT_OCCUPIED: &str = "its input is occupied; the message was not typed";

// The tower gets only an exit status from its helper. Keep arbitrary console
// text and command output out of the delivery log.
#[cfg(windows)]
pub(crate) const SEND_ERRORS: &[(i32, &str)] = &[
    (20, INPUT_CLOSED),
    (21, INPUT_OCCUPIED),
    (22, UNVERIFIED_TERMINAL),
    (23, "its terminal is no longer taking chat input"),
    (24, "the whole message could not be pasted"),
    (25, NOT_SUBMITTED),
    (26, "the message cannot be pasted into its terminal"),
];

#[cfg(windows)]
const UNVERIFIED_TERMINAL: &str = "could not verify which terminal has this conversation open";
#[cfg(windows)]
const NOT_SUBMITTED: &str = "the message was pasted but its terminal could not be verified for submission";

/// A redraw can briefly leave the composer incomplete. Only retry looking at it,
/// before any keys have been written. A visible draft ends the attempt immediately.
#[cfg(any(windows, test))]
fn wait_for_input(input: &Input, mut read: impl FnMut() -> Result<Vec<String>, String>, mut wait: impl FnMut()) -> Result<(), String> {
    for attempt in 0..5 {
        match input_open(&read()?, input) {
            Err(e) if e == INPUT_CLOSED && attempt < 4 => wait(),
            result => return result,
        }
    }
    unreachable!()
}

/// This program, as the helper that reaches a console.
fn helper() -> std::process::Command {
    let mut cmd = airband_io::child::command(std::env::current_exe().unwrap_or_else(|_| "airband".into()));
    cmd.arg("screen");
    cmd
}

/// `airband screen read <pid>`: print what the console of that process shows. `airband screen press <pid>
/// <Up|Down|Enter> <times>`: press that key so many times there. Run by the tower, on Windows.
pub(crate) fn command(args: &[String]) -> Result<(), String> {
    let pid = |s: Option<&String>| s.and_then(|p| p.parse::<u32>().ok()).ok_or("which process? airband screen read <pid>");
    match args.first().map(String::as_str) {
        Some("read") => console::read(pid(args.get(1))?).map(|lines| lines.iter().for_each(|l| println!("{l}"))),
        #[cfg(windows)]
        Some("send-agy") => {
            let pid = pid(args.get(1))?;
            let id = args.get(2).ok_or("which Antigravity conversation?")?;
            let words = std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?;
            console::send_agy(pid, id, &words)
        }
        Some("press") => {
            let key = match args.get(2).map(String::as_str) {
                Some(k @ ("Up" | "Down" | "Enter")) => k,
                _ => return Err("Up, Down or Enter?".into()),
            };
            let times = args.get(3).and_then(|t| t.parse::<usize>().ok()).ok_or("how many times?")?;
            console::press(pid(args.get(1))?, key, times)
        }
        _ => Err("airband screen read <pid> | press <pid> <Up|Down|Enter> <times>".into()),
    }
}

#[cfg(not(windows))]
mod console {
    pub(super) fn read(_: u32) -> Result<Vec<String>, String> {
        Err("a console is read only on Windows".into())
    }
    pub(super) fn press(_: u32, _: &str, _: usize) -> Result<(), String> {
        Err("a console is reached only on Windows".into())
    }
}

/// The console a process is attached to, reached by attaching this one to it: its visible lines read, and keys
/// put in its input as if typed.
#[cfg(windows)]
mod console {
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::Console::{AttachConsole, CONSOLE_SCREEN_BUFFER_INFO, COORD, ENABLE_VIRTUAL_TERMINAL_INPUT, ENHANCED_KEY, FreeConsole, GetConsoleMode, GetConsoleScreenBufferInfo, INPUT_RECORD, INPUT_RECORD_0, KEY_EVENT, KEY_EVENT_RECORD, KEY_EVENT_RECORD_0, ReadConsoleOutputCharacterW, WriteConsoleInputW};

    /// This process attached to the console of `pid`, and one of that console's buffers opened.
    struct Opened(HANDLE);
    impl Drop for Opened {
        fn drop(&mut self) {
            // SAFETY: a handle this opened and has not closed
            unsafe { CloseHandle(self.0) };
        }
    }
    fn opened(pid: u32, buffer: &str) -> Result<Opened, String> {
        // SAFETY: plain calls with no pointers; one console at a time, so this process's own is let go first
        let attached = unsafe {
            FreeConsole();
            AttachConsole(pid)
        };
        if attached == 0 {
            return Err(format!("could not reach the console of process {pid}: {}", std::io::Error::last_os_error()));
        }
        let name: Vec<u16> = buffer.encode_utf16().chain(Some(0)).collect();
        // SAFETY: name is a NUL-ended wide string; the handle given is closed when dropped
        let h = unsafe { CreateFileW(name.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
        if h == INVALID_HANDLE_VALUE {
            return Err(format!("could not open its {buffer}: {}", std::io::Error::last_os_error()));
        }
        Ok(Opened(h))
    }

    pub(super) fn read(pid: u32) -> Result<Vec<String>, String> {
        let out = opened(pid, "CONOUT$")?;
        // SAFETY: an all-zero CONSOLE_SCREEN_BUFFER_INFO is a valid value for the call to fill
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
        // SAFETY: out is an open console buffer, info is this call's to fill
        if unsafe { GetConsoleScreenBufferInfo(out.0, &mut info) } == 0 {
            return Err(format!("could not read its console: {}", std::io::Error::last_os_error()));
        }
        let w = info.srWindow;
        let width = (w.Right - w.Left + 1).max(0) as usize;
        let mut lines = Vec::new();
        for y in w.Top..=w.Bottom {
            let mut row = vec![0u16; width];
            let mut got = 0u32;
            // SAFETY: row holds `width` characters, which is how many are asked for
            if unsafe { ReadConsoleOutputCharacterW(out.0, row.as_mut_ptr(), width as u32, COORD { X: w.Left, Y: y }, &mut got) } == 0 {
                return Err(format!("could not read its console: {}", std::io::Error::last_os_error()));
            }
            row.truncate(got as usize);
            lines.push(String::from_utf16_lossy(&row).trim_end().to_string());
        }
        Ok(lines)
    }

    /// Paste into an empty Antigravity composer. A menu or a partly typed prompt stays untouched.
    pub(super) fn send_agy(pid: u32, id: &str, words: &str) -> Result<(), String> {
        // A short race with discovery can clear on a second look. A single
        // Windows query can itself take seconds on a busy machine.
        let owns = || {
            let start = std::time::Instant::now();
            for _ in 0..6 {
                match crate::adapters::agy_owner(id) {
                    Some(owner) => return owner == pid,
                    None if start.elapsed() >= std::time::Duration::from_secs(2) => return false,
                    None => std::thread::sleep(std::time::Duration::from_millis(25)),
                }
            }
            false
        };
        if !owns() { return Err(super::UNVERIFIED_TERMINAL.into()); }
        let _one = airband_io::files::lock(&crate::config::dir().join("terminal-input").join(id)).map_err(|e| e.to_string())?;
        let input = super::input_of(crate::adapters::tools::antigravity_cli::NAME).ok_or("its row does not say how its chat input looks")?;
        if words.trim().is_empty() || words.chars().any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t')) {
            return Err("the message cannot be pasted into its terminal".into());
        }
        super::wait_for_input(&input, || read(pid), || std::thread::sleep(std::time::Duration::from_millis(100)))?;
        let input = opened(pid, "CONIN$")?;
        let mut mode = 0;
        // SAFETY: input is the open console input handle and mode is writable.
        if unsafe { GetConsoleMode(input.0, &mut mode) } == 0 || mode & ENABLE_VIRTUAL_TERMINAL_INPUT == 0 || !owns() {
            return Err("its terminal is no longer taking chat input".into());
        }
        let pasted = format!("\x1b[200~{}\x1b[201~", words.replace("\r\n", "\n").replace('\r', "\n"));
        let keys: Vec<_> = pasted.encode_utf16().flat_map(|ch| key(0, 0, ch, false)).collect();
        let mut written = 0;
        // SAFETY: keys holds the indicated number of initialized console input records.
        if unsafe { WriteConsoleInputW(input.0, keys.as_ptr(), keys.len() as u32, &mut written) } == 0 || written as usize != keys.len() {
            return Err("the whole message could not be pasted".into());
        }
        if crate::adapters::agy_owner(id) != Some(pid) { return Err(super::NOT_SUBMITTED.into()); }
        press(pid, "Enter", 1)
    }

    /// One key, down then up, as its virtual key, its scan code, the character it types, and whether it is one of
    /// the keys apart from the typing ones (the arrows).
    fn key(vk: u16, scan: u16, ch: u16, enhanced: bool) -> [INPUT_RECORD; 2] {
        let one = |down: bool| INPUT_RECORD {
            EventType: KEY_EVENT as u16,
            Event: INPUT_RECORD_0 { KeyEvent: KEY_EVENT_RECORD { bKeyDown: i32::from(down), wRepeatCount: 1, wVirtualKeyCode: vk, wVirtualScanCode: scan, uChar: KEY_EVENT_RECORD_0 { UnicodeChar: ch }, dwControlKeyState: if enhanced { ENHANCED_KEY } else { 0 } } },
        };
        [one(true), one(false)]
    }

    /// A key pressed so many times in the console's input. A tool that reads its console as a terminal does
    /// (`ENABLE_VIRTUAL_TERMINAL_INPUT`, as Claude Code does) takes only the characters typed, so there an arrow
    /// goes as the characters a terminal sends for it (ESC [ A or B); elsewhere as the arrow key itself.
    pub(super) fn press(pid: u32, which: &str, times: usize) -> Result<(), String> {
        let input = opened(pid, "CONIN$")?;
        let mut mode = 0u32;
        // SAFETY: input is an open console input buffer, mode is this call's to fill
        let as_terminal = unsafe { GetConsoleMode(input.0, &mut mode) } != 0 && mode & ENABLE_VIRTUAL_TERMINAL_INPUT != 0;
        let typed = |text: &[u8]| text.iter().flat_map(|&c| key(0, 0, u16::from(c), false)).collect::<Vec<_>>();
        let one: Vec<INPUT_RECORD> = match (which, as_terminal) {
            ("Enter", _) => key(0x0D, 0x1C, u16::from(b'\r'), false).to_vec(),
            ("Down", true) => typed(b"\x1b[B"),
            ("Up", true) => typed(b"\x1b[A"),
            ("Down", false) => key(0x28, 0x50, 0, true).to_vec(),
            ("Up", false) => key(0x26, 0x48, 0, true).to_vec(),
            _ => return Err(format!("no key called {which}")),
        };
        let keys: Vec<INPUT_RECORD> = std::iter::repeat_n(one, times).flatten().collect();
        let mut put = 0u32;
        // SAFETY: keys holds keys.len() records, which is how many are written
        if unsafe { WriteConsoleInputW(input.0, keys.as_ptr(), keys.len() as u32, &mut put) } == 0 {
            return Err(format!("could not press keys in its console: {}", std::io::Error::last_os_error()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    /// A menu as a coding tool draws one, in a box, with a pointer at the choice picked now and a line under one
    /// that says more: what it asks, each choice by its words, and where the pointer is.
    #[test]
    fn a_menu_in_a_box_is_read_with_what_it_asks_and_where_the_pointer_is() {
        let screen = lines(
            "> earlier work\n\
             ╭──────────────────────────────────────────╮\n\
             │ You've hit your limit · resets 3pm       │\n\
             │                                          │\n\
             │   1. Stop and wait for limit to reset    │\n\
             │ ❯ 2. Switch to extra usage               │\n\
             │      Pay as you go for usage past it     │\n\
             │   3. Upgrade your plan                   │\n\
             ╰──────────────────────────────────────────╯\n",
        );
        let menu = menu_in(&screen).unwrap();
        assert_eq!(menu.question, "You've hit your limit · resets 3pm");
        assert_eq!(menu.options, ["Stop and wait for limit to reset", "Switch to extra usage", "Upgrade your plan"]);
        assert_eq!(menu.at, 1);
    }

    /// Numbers in what an agent wrote are not a menu, and only the last menu on the screen is read.
    #[test]
    fn a_numbered_list_in_its_words_is_not_taken_for_the_menu_below_it() {
        let screen = lines(
            "Steps:\n\
             1. one\n\
             The account changed. Continue?\n\
             ❯ 1. Yes\n\
               2. No, exit\n",
        );
        let menu = menu_in(&screen).unwrap();
        assert_eq!((menu.question.as_str(), menu.options.len(), menu.at), ("The account changed. Continue?", 2, 0));
        assert!(menu_in(&lines("1. only one\nand words")).is_none(), "one choice is no menu");
        assert!(menu_in(&lines("nothing here")).is_none());
        // a numbered list an agent wrote, with no pointer, is no menu, however it ends
        assert!(menu_in(&lines("Next steps:\n1. Deploy the site\n2. Delete the old bucket\n")).is_none());
        // two pointers say nothing of which is picked
        assert!(menu_in(&lines("Pick:\n> 1. Yes\n> 2. No\n")).is_none());
        // more choices than are read: the pointer could be on one not read, so none is
        let long: String = (1..=MOST + 1).map(|n| format!("{}{n}. choice {n}\n", if n == MOST + 1 { "❯ " } else { "  " })).collect();
        assert!(menu_in(&lines(&format!("Which?\n{long}"))).is_none());
    }

    /// His answer is made only on the menu he was shown: the pointer is found where it is now, and a screen that
    /// has moved on (another question, other choices, or none) takes no keys.
    #[test]
    fn a_choice_is_made_only_on_the_menu_he_was_shown_from_where_its_pointer_is_now() {
        let shown = menu_in(&lines("Continue?\n❯ 1. Yes\n  2. No, exit\n")).unwrap();
        assert_eq!(still_shows(&shown, &lines("Continue?\n  1. Yes\n❯ 2. No, exit\n")), Some(1), "moved at the computer");
        assert_eq!(still_shows(&shown, &lines("Continue?\n❯ 1. Yes\n  2. No, exit\n")), Some(0));
        assert_eq!(still_shows(&shown, &lines("Delete the folder?\n❯ 1. Yes\n  2. No, exit\n")), None, "another question");
        assert_eq!(still_shows(&shown, &lines("Continue?\n❯ 1. Yes\n  2. Yes, always\n  3. No\n")), None, "other choices");
        assert_eq!(still_shows(&shown, &lines("> working on it\n")), None, "answered at the computer");
    }

    /// A menu in a real tmux pane, of a server of the test's own: read off its screen, and his choice picked by
    /// moving to it and pressing Enter. Left out where tmux is not installed.
    #[cfg(unix)]
    #[test]
    fn a_menu_in_a_tmux_pane_is_read_and_answered() {
        let Some(pane) = tmux_menu::Pane::start("read") else { return };
        let screen = Screen::Tmux(pane.name.clone());
        let mut menu = None;
        for _ in 0..50 {
            menu = read(&screen).ok().and_then(|l| menu_in(&l));
            if menu.as_ref().is_some_and(|m| m.options.len() == 3) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let menu = menu.expect("the menu on its screen");
        assert_eq!((menu.question.as_str(), menu.options.len(), menu.at), ("You have hit your limit", 3, 0));
        // an answer to a menu it no longer shows presses nothing: the pointer is still on the first choice below
        let other = Menu { question: "Delete the folder?".into(), ..menu.clone() };
        assert!(!pick_if_shown(&screen, &other, 2).unwrap());
        assert!(pick_if_shown(&screen, &menu, 1).unwrap());
        assert_eq!(pane.picked().as_deref(), Some("Switch to extra usage"));
    }

    /// A menu that does not move with the arrows is never answered with Enter: the pointer is waited for on his
    /// choice, and it never shows there. Left out where tmux is not installed.
    #[cfg(unix)]
    #[test]
    fn enter_is_pressed_only_once_the_pointer_shows_on_his_choice() {
        let Some(pane) = tmux_menu::Pane::deaf("deaf") else { return };
        let screen = Screen::Tmux(pane.name.clone());
        let mut menu = None;
        for _ in 0..50 {
            menu = read(&screen).ok().and_then(|l| menu_in(&l));
            if menu.as_ref().is_some_and(|m| m.options.len() == 3) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let menu = menu.expect("the menu on its screen");
        assert!(pick_if_shown(&screen, &menu, 2).is_err());
        assert_eq!(still_shows(&menu, &read(&screen).unwrap()), Some(0), "still open, on the choice it was on");
    }

    /// A tool's chat input is typed into only when it is open and empty, as its row says it looks: words it
    /// shows while open, its empty input's words, the rules around it. Anything else is refused without reporting the contents of the screen.
    #[test]
    fn words_are_typed_only_into_a_chat_input_that_shows_open_and_empty_as_its_row_says() {
        let input = Input { ready: vec!["? for shortcuts".into()], empty: vec!["Type a message".into()] };
        let rule = "─".repeat(20);
        let screen = |typed: &str, last: &str| lines(&format!("some work\n{rule}\n> {typed}\n{rule}\n  {last}\n\n"));
        assert!(input_open(&screen("", "? for shortcuts"), &input).is_ok());
        assert!(input_open(&screen("Type a message", "? for shortcuts · model"), &input).is_ok());
        let occupied = input_open(&screen("half a sentence", "? for shortcuts"), &input).unwrap_err();
        assert!(occupied.contains("occupied") && !occupied.contains("half a sentence"), "{occupied}");
        let reworded = input_open(&screen("", "Press ? for help"), &input).unwrap_err();
        assert!(reworded.contains("not open") && !reworded.contains("Press ? for help"), "{reworded}");
        assert!(input_open(&lines("1. Yes\n2. No\n"), &input).is_err(), "a menu is not its input");
    }

    #[test]
    fn a_redraw_can_finish_but_a_draft_is_never_waited_out() {
        let input = Input { ready: vec!["esc to cancel".into()], empty: vec![] };
        let rule = "\u{2500}".repeat(20);
        let frame = |draft: &str| lines(&format!("{rule}\n> {draft}\n{rule}\nesc to cancel"));
        let mut frames = [vec![], frame("")].into_iter();
        assert!(wait_for_input(&input, || Ok(frames.next().unwrap()), || {}).is_ok());
        assert_eq!(wait_for_input(&input, || Ok(frame("private")), || panic!("draft")), Err(INPUT_OCCUPIED.into()));
        let mut waits = 0;
        assert!(wait_for_input(&input, || Ok(vec![]), || waits += 1).is_err());
        assert_eq!(waits, 4);
    }

    /// Antigravity's row says how its chat input looks, in a shape this reads.
    #[test]
    fn antigravitys_row_says_how_its_chat_input_looks() {
        let input = input_of(crate::adapters::tools::antigravity_cli::NAME).expect("its row's terminal_input");
        assert!(!input.ready.is_empty() && !input.empty.is_empty());
    }

    /// An agent the tower runs has no screen; one in a tmux pane has that pane.
    #[test]
    fn the_screen_of_an_agent_is_its_tmux_pane_and_one_the_tower_runs_has_none() {
        let tmux = Agent { deliver: Some(Deliver::Keys { terminal: "tmux".into(), pane: "%3".into() }), ..crate::adapters::agent_with("a", "test") };
        assert_eq!(of(&tmux), Some(Screen::Tmux("%3".into())));
        let held = Agent { deliver: Some(Deliver::Held), pid: Some(7), ..crate::adapters::agent_with("b", "test") };
        assert_eq!(of(&held), None);
    }
}

/// A tmux server of a test's own with one pane in it showing a menu that moves with the arrow keys and writes,
/// on Enter, which choice it was on. One at a time: tmux is told where its server is through the environment.
#[cfg(all(test, unix))]
pub(crate) mod tmux_menu {
    use std::path::PathBuf;
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    pub(crate) struct Pane {
        pub(crate) name: String,
        dir: PathBuf,
        _one: std::sync::MutexGuard<'static, ()>,
    }

    impl Pane {
        /// Started, or nothing where tmux or python3 is not installed.
        pub(crate) fn start(name: &str) -> Option<Pane> {
            Pane::started(name, true)
        }

        /// One whose menu does not move with the arrows, as a tool that does not take them as they were pressed.
        pub(crate) fn deaf(name: &str) -> Option<Pane> {
            Pane::started(name, false)
        }

        fn started(name: &str, arrows: bool) -> Option<Pane> {
            if airband_io::child::command("tmux").arg("-V").output().is_err() || airband_io::child::command("python3").arg("-V").output().is_err() {
                return None;
            }
            let one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
            let dir = std::env::temp_dir().join(format!("airband-screen-{name}-{}", std::process::id()));
            airband_io::files::remove_folder(&dir).ok();
            airband_io::files::make_folder(&dir).unwrap();
            // a server in a folder of the test's own, never his: run from inside his tmux, `TMUX` would name his
            // SAFETY: only tmux reads them, and only these tests start tmux, one at a time
            unsafe {
                std::env::remove_var("TMUX");
                std::env::set_var("TMUX_TMPDIR", &dir);
            }
            let script = format!(
                "import sys,tty\narrows={}\nopts=['Stop and wait','Switch to extra usage','Upgrade']\nat=0\n\
def draw():\n print('\\x1b[2J\\x1b[H', end='')\n print('You have hit your limit')\n for i,o in enumerate(opts): print(('> ' if i==at else '  ')+str(i+1)+'. '+o)\n sys.stdout.flush()\n\
tty.setraw(0)\ndraw()\nwhile True:\n c=sys.stdin.read(1)\n if c=='\\x1b':\n  sys.stdin.read(1); d=sys.stdin.read(1)\n  if arrows: at=min(at+1,2) if d=='B' else max(at-1,0)\n  draw()\n elif c in '\\r\\n':\n  open({:?},'w').write(opts[at]); break\n",
                if arrows { "True" } else { "False" },
                dir.join("picked").display().to_string()
            );
            airband_io::files::write_atomic(&dir.join("menu.py"), script.as_bytes()).unwrap();
            let started = airband_io::child::command("tmux").args(["new-session", "-d", "-s", name, "-x", "80", "-y", "20", "python3", &dir.join("menu.py").display().to_string()]).status().unwrap();
            assert!(started.success());
            Some(Pane { name: name.to_string(), dir, _one: one })
        }

        /// The choice the menu was on when Enter was pressed, once it has written it.
        pub(crate) fn picked(&self) -> Option<String> {
            for _ in 0..50 {
                if let Some(got) = airband_io::files::read_text(&self.dir.join("picked")).ok().flatten().filter(|t| !t.is_empty()) {
                    return Some(got);
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            None
        }
    }

    impl Drop for Pane {
        fn drop(&mut self) {
            airband_io::child::command("tmux").arg("kill-server").status().ok();
            airband_io::files::remove_folder(&self.dir).ok();
        }
    }
}
