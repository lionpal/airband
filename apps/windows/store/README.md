# airband in the Microsoft Store

The Windows app goes to the Store as an MSIX package: `scripts\store-windows.ps1` builds it, and Charles uploads it
in Partner Center. The listing to paste is in `listing.md`, its pictures in `screenshots/` and `art/`.

## Once, in Partner Center

1. **The developer account.** Sign up at https://storedeveloper.microsoft.com with the Microsoft account that will
   own the app.
   - *Company* (recommended): the Store then names "Lols Lol, Co." as the publisher, as the App Store does. Microsoft
     checks the company (its domain email, and that he may act for it) before the account can publish, which takes
     a few days, and charges a one-time fee (about US$99).
   - *Individual*: free and quick, but the Store names him, not the company, and it cannot be turned into a company
     account later.
2. **The name.** Apps and games → New product → MSIX or PWA app → `airband` → Check availability → Reserve product
   name. If it is taken, `airband - agents on air`, the App Store's name.
3. **Product identity.** Apps and games → airband → Product management → Product identity. Send back these three,
   exactly as shown there:
   - `Package/Identity/Name` (like `12345LolsLolCo.airband`)
   - `Package/Identity/Publisher` (like `CN=1A2B3C4D-…`)
   - `Package/Properties/PublisherDisplayName` (like `Lols Lol, Co.`)

   and, for the site's "Get it from Microsoft" link, the **Store ID** on the same page (like `9N…`).

They go into `apps/windows/store/store.json` (`Name`, `Publisher`, `PublisherDisplayName`), the one place the
package reads who it is from. Until then it holds placeholders: the package builds and installs here, and the Store
refuses it.

## Each release

1. On this PC: `scripts\store-windows.ps1`. It builds the core and the app for x64 and arm64, packages each, and
   bundles them into `apps\windows\store\build\airband_<version>.msixupload`.
   - The version is the Apple app's: `MARKETING_VERSION` and `CURRENT_PROJECT_VERSION` in `apps/apple/project.yml`,
     as `1.3.139.0`. The Store takes a package only above the last one; when Windows ships twice without a TestFlight
     upload in between, give the next number: `-Build 140`.
   - arm64 needs, once: `rustup target add aarch64-pc-windows-msvc`, and in the Visual Studio Installer → Modify →
     Individual components, "MSVC v143 - VS 2022 C++ ARM64/ARM64EC build tools (Latest)". Until then,
     `-Arch x64` builds the x64 package alone, which the Store also takes (Arm PCs then run it emulated).
2. Optionally, `-Check` runs the Windows App Certification Kit on the bundle, the checks the Store runs; Windows asks
   to run it as administrator.
3. Partner Center → airband → Start your submission (or Update, from the second release):
   - Packages: drop the `.msixupload`.
   - Store listings → English (United States): from `listing.md` (the first time; after, only "What's new").
   - Properties, Age ratings, Pricing and availability (Free; all markets): the first time, from `listing.md`.
   - Submission options → restricted capabilities: the `runFullTrust` reason in `listing.md`.
   - Submit. Certification takes from hours to a few days; the Store signs the package, and installed copies update
     themselves.

## Trying the package here first

`scripts\store-windows.ps1 -Arch x64 -Test` also makes the x64 package under an identity of its own
(`airband.StoreTest`, shown as "airband (Store test)"), laid out in `apps\windows\store\build\test`. With Developer
Mode on (Settings → System → For developers), install and remove it with:

    Add-AppxPackage -Register apps\windows\store\build\test\AppxManifest.xml
    Get-AppxPackage airband.StoreTest | Remove-AppxPackage

It keeps its own files and changes neither his installed copy nor the Store's. While it is installed it also claims
airband:// links, so Windows may ask which app opens one.

## What is different in the Store's package

The same app, built from the same code; `Packaged.cs` tells it which it is. As a package:

- **Its files** are in the package's own folder (`%LOCALAPPDATA%\Packages\<family>\LocalState`), not
  `%LOCALAPPDATA%\dev.airband.windows`, and go when it is uninstalled. It does not see the pairings of the copy
  `scripts\install-windows.ps1` installed: he pairs it again (`airband pair`).
- **airband:// links** are declared in the package; the app no longer writes `HKCU\Software\Classes\airband`.
- **Opening at sign-in** is the package's startup task, which Windows lists under Settings → Apps → Startup and in
  Task Manager. The app turns it on at its first start, as the program does, and the Settings switch turns it on
  and off. Once he turns it off in Windows' own Settings, only Windows' Settings can turn it on again: the app's
  switch then stays off.
- **Talk in the taskbar button's menu** is Windows' own jump list for the package (a link to the program's file
  would start a second copy outside the package).
- **The microphone**: Windows asks him once, and lists airband under Privacy & security → Microphone by itself, not
  under "desktop apps".
- **Notifications** are the package's: a click or a button starts the app, or reaches the one running, through the
  notification activator the package declares.

With both installed, both claim airband:// links. Once he uses the Store's, the program is removed by deleting
`%LOCALAPPDATA%\Programs\airband` and its Start menu shortcut, the `airband` value under
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, and `HKCU\Software\Classes\airband`.

## Why self-contained

The package carries the Windows App SDK's runtime inside it, as the program does, rather than depending on the
shared runtime package the Store would install beside it. The Store accepts both. Self-contained, the package runs
the runtime he has been running every day, needs nothing else installed (so the same package installs here for a
test), and does not change under the app when Microsoft updates the shared runtime. It costs some 30 MB a processor,
which the Store does not mind.
