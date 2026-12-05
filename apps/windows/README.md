# airband for Windows

The phone's chat in a window, as the Mac app is: his teams and agents down the left, the chat of what he picks
beside them, or the grid of every agent at work or waiting on him (Ctrl+G). Drawn with WinUI 3 (the Windows App
SDK), over the same Rust core as the iPhone and Mac apps: every rule is the core's, and what only a desktop draws
(who is on the grid, which questions get a notification, team colours, the words of its own screens) is in
`crates/airband-radio/src/desk/desktop.rs`, which the Mac reads too.

## Build

Needs Rust, the .NET 10 SDK, and uniffi-bindgen-cs at the version of UniFFI the core uses:

    cargo install uniffi-bindgen-cs --git https://github.com/NordSecurity/uniffi-bindgen-cs --tag v0.12.1+v0.32.2

Then, from the repository:

    scripts\build-windows.ps1 -Run

It builds the core (`airband_radio.dll`), generates its C# module into `apps/windows/Generated` (not kept in git),
and publishes the app into `apps/windows/build`, self-contained: copy that folder anywhere and run `Airband.exe`.
`-Arm64` builds for Windows on Arm.

## What it keeps

`%LOCALAPPDATA%\dev.airband.windows`: the core's chat and choices in `radio`, and the pairing links and keys in
`vault`, each file sealed for him alone on this computer by the Data Protection API. A copy on another computer
opens nothing. Beside them, empty files say how he left the window: `grid-on`, `show-whole` (Settings' "Show whole
messages"), and `first-run-done` once he has been through the first run.

## Not yet

- Talking and listening: the core is told this host cannot record or play, so typing and the buttons are the way in.
- Attaching files, starting a new agent, and the slash and @ pickers: the core has them; the window does not draw
  them yet.
- A push service: as on the Mac, notifications come from the app while it runs, never when it is closed.
