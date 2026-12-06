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

To use it as his own copy, install it: `scripts\install-windows.ps1` (again after each build, to update it). It
goes into `%LOCALAPPDATA%\Programs\airband` with airband in the Start menu, and it is the copy paired with his
computers. A copy run from `apps\windows\build` in development (`apps\windows\tools\ui.ps1 -Start`) keeps a data
folder of its own and stays out of his way: behind his windows, with no notifications or airband:// links.

The app does not open itself when he signs in to Windows: he opens it. What starts at sign-in is airband itself
(the tower), which `airband start` asks about.

## From airband.dev

This app is the **client**: it follows and talks to the agents, as the phone does. It is not the **tower** (airband
itself, `install.ps1`, on each computer the agents run on), and does not replace it. Anyone installs the client with

    irm https://airband.dev/install-client.ps1 | iex

which downloads the current version, checks it against the version's list of files signed with airband's release
key (`docs/release-signing.md`), and installs it as `scripts\install-windows.ps1` does (that
script runs the same installer, `site\install-client.ps1`, on a build made here). Run again, it updates; `-Version`
installs another, `-To` another folder (with no Start menu entry), `-NoOpen` leaves it closed:
`& ([scriptblock]::Create((irm https://airband.dev/install-client.ps1))) -To $env:TEMP\client -NoOpen`.

To release a version: `scripts\package-windows-client.ps1` builds it into
`dist\airband-client-<version>-windows-x64.zip` (and arm64, where this computer can build for it), with its
checksum beside it, at the Store's version (`scripts\windows-version.ps1`: the Apple app's version and build); then
`scripts/publish-windows-client.sh <version>` puts it under `airband.dev/releases/client/windows/<version>/` and,
once each file is served whole and matches, signs the version's list of files (`scripts/sign-release.sh client`, with
the release key this PC keeps) and names it in `releases/client/windows/latest.json`. A published version
is never replaced: raise the build to publish another. A copy installed this way carries its version and asks
`latest.json` at start (`Update.cs`); when a newer one is there, a bar says so. Its Update downloads that version's
signed list and the zip it names for this PC, has the core check both against the key built into it
(`desk/client_release.rs`), unpacks it, and installs it with the `install-client.ps1` that came inside its own zip:
nothing airband.dev serves is run. A copy built here or by the Store has no version stamped in it and never asks.

Nothing is signed yet (no code-signing certificate): a file PowerShell downloads carries no mark that it came from
the internet, so SmartScreen does not stop it, where a browser's download would be stopped. So the site gives the
PowerShell line and no link to the zip.

## The Store

For the Microsoft Store, `scripts\store-windows.ps1` builds the same app as an MSIX package: what to do in Partner
Center, and how the package differs, is in `apps/windows/store/README.md`.

## What it keeps

`%LOCALAPPDATA%\dev.airband.windows` (the Store's package keeps the same in its own `LocalState` instead):

- `vault`: his pairing links and keys, each file sealed for him alone on this computer by the Data Protection API
  (`Vault.cs`). A copy on another computer opens nothing.
- `radio`: the core's chat and choices, not sealed. His recordings waiting to go are in a folder of it that only he can read (`TakesFolder.cs`), left out of
  Windows Search.
- Beside them, empty files say how he left the window: `grid-on`, `show-whole` (Settings' "Show whole messages"),
  and `first-run-done` once he has been through the first run.
