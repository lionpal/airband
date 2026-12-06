# Apple work: handover from the Mac mini to the MacBook Pro (2026-12-06)

Charles moved all Mac and iOS work for airband to the MacBook Pro. This is what the Mac mini lead knew.

## 1. Work in flight

**Branches on origin**
- `mac/handover`: local main from the Mac mini. It's origin/main (b9e2da36) plus:
  - mac/wide-layout: the sidebar only at ≥800 pt, and the chat capped at 680 pt
  - mac/picture-viewer: bars, pen on any picture, mic and keyboard with the picture attached, full-resolution attachments
  - mac/mac-parity
  - the TestFlight 145 bump
  - tools/asc

  **Not yet through scripts/check.sh.** Run the check, then push to main (the rule: in the same command as a passing check).
- Agents on the Mac mini are wrapping up and pushing these, so check origin for:
  - `mac/new-agent-card`: the team's + opens one New agent card (computer, tool, folder slide, settings from defaults), and the app opens the new agent's chat after Start. The settings section waits for the PC's pc/agent-defaults record.
  - `mac/lag`: measuring the iPhone UI lag Charles reported on 144 (feed with many lines, badges, the "agents are working" row). Read its commit message for findings.
  - `fix/stuck-swipe`: the chat frozen halfway through a slide (screenshot from 144). Not reproduced yet when stopped.
  - `mac/review-video`: a first-launch screen recording for App Review. Not attached.

**App Store Connect**
- iOS 1.3 (144) is **WAITING_FOR_REVIEW** and releases on its own when approved.
  - Charles asked for expedited review (no reason given).
  - The review notes say "NO ACCOUNTS" first.
- TestFlight 145 is uploaded and in the testers group. It has:
  - the card reply row
  - answered cards shown as plain lines
  - keep-pick
  - the Duo layout
  - the picture viewer
- The Mac app: TestFlight 1.3 (130) is internal only and predates the pairing fix. Charles wants the next Mac build to go to **external** TestFlight together with the next iOS build. Before that, it needs a hands-on pass on a real Mac:
  - pairing from his phone (Settings, Add a device, Paste link)
  - the picture viewer
  - the account-switch alerts
  - the "agents are working" panel while typing
  - Chat > Type (⌘T)

  The Mac App Store version is untouched and not approved.
- Rule: no App Store submission without UI tests, a hands-on simulator pass and his TestFlight OK, unless he says "submit now". Never expire the TestFlight build his phone runs before he has the new one.

**Open bugs on the Apple side**
- The stuck half-slide in the chat (fix/stuck-swipe).
- UI lag (mac/lag).
- Moving the Swift onto the core's shared wording and pen code (desk/spoken.rs, desk/ink.rs, from the PC's Windows parity work), so the apps match.
- New agent card settings rows, once pc/agent-defaults lands.
- One UI test failed on the picture-viewer branch, unconfirmed whether it fails on main: `ComposerUITests/testAccountsOffersTheCommandToAdd`.

## 2. What the Apple builds need that isn't in the repo

**apps/apple/.env.testflight** (gitignored). The variable names are below; values are only on the Mac mini.
- **App Store Connect API key:** `ASC_KEY_ID`, `ASC_ISSUER_ID`, `ASC_KEY_PATH`. The .p8 lives in `~/.appstoreconnect/private_keys/` on the Mac mini.
- **Team:** 6LYK439Z4F.
- **Signing certificate:** `AIRBAND_IOS_SIGN`, by its name in the login keychain.
- **Mac installer certificate:** `AIRBAND_MAC_INSTALLER_KEYCHAIN` and `AIRBAND_MAC_INSTALLER_KEYCHAIN_PASSWORD`, in a keychain file of its own.
- **scripts/testflight-mac.sh** also reads `AIRBAND_MAC_SIGN` and `TEAM_ID`.

**Other keys on the Mac mini, by path only:**
- APNs key: `~/code/keys/AuthKey_RD356UNA2L.p8`
- ASC invite key: `~/code/keys/AuthKey_9526U2JJH6.p8`
- Tower release signing key: `~/code/keys/lolslol-signing.key` (mode 600)
- Catalog signing key: `~/code/keys/airband-catalog.key`
- GitHub token: `~/code/keys/github-airband-dev.token`
- Cloudflare and Namecheap: `~/code/keys/cloudflare-*.env` and `namecheap.env`
- AWS build account profile: `lionpal-builds` in ~/.aws

**1Password:** the Mac mini lead never used 1Password for any of these and doesn't know of any items. Assume they **exist only on the Mac mini** until Charles puts them in 1Password. Never send the values over airband.

**Not covered here:**
- Provisioning profiles: in `~/Library/Developer/Xcode/UserData/Provisioning Profiles` and `~/Library/MobileDevice/Provisioning Profiles`. fastlane in testflight.sh fetches them through the ASC key.
- The signing certificates: in the Mac mini's login keychain. To move them, export the .p12 from Keychain Access; Charles has to do that himself.

## 3. Tooling and habits

- **Tools on the Mac mini:**
  - Xcode 27.2
  - XcodeGen 2.47.0
  - Rust targets: aarch64-apple-darwin, aarch64-apple-ios, aarch64-apple-ios-sim, x86_64-apple-darwin, and others
  - sccache (`RUSTC_WRAPPER=sccache`)
- **Build output:** goes to an external SSD on the Mac mini (/Volumes/t5-Ruvmnn). There, use `git -c core.fileMode=false`.
- **TestFlight:**
  1. Make a detached worktree of main.
  2. Set its project.yml CURRENT_PROJECT_VERSION to N-1.
  3. Run `set -a; . apps/apple/.env.testflight; set +a; bash scripts/testflight.sh`. It bumps to N and uploads.
  4. Copy the bump into main's project.yml, and add `{ "app": "1.3 (N)", "where": "testflight", "radio": {"oldest": 8, "newest": 9} }` to apps/apple/live-builds.json.
  5. Commit "TestFlight N".
- **tools/asc** (needs PyJWT):
  - `python3 add140.py N` waits for build N to be VALID and adds it to the testers group.
  - `V=$(cat v13.id) python3 swap.py N` swaps build N into the 1.3 review submission. On a 409, PATCH the READY_FOR_REVIEW submission with `submitted: true`.
  - v13.id is the 1.3 appStoreVersion id.
- **Signed Mac app:** `MAC_BUILD=<dir> MAC_OUT=<dir> bash scripts/testflight-mac.sh archive`, then `ditto` into /Applications. Quit it only by PID.
- **Tower release:**
  1. Bump Cargo.toml line 6, then `cargo update -w --offline`.
  2. Push, then `gh workflow run release.yml`. The first run stops until the Mac files are published.
  3. `scripts/package.sh aarch64-apple-darwin x86_64-apple-darwin`.
  4. `AWS_PROFILE=lionpal-builds BUCKET=airbandsite-pages127dfd1a-5h0n85u88xkm scripts/publish-mac.sh`.
  5. Run release.yml again.
  6. Check that https://airband.dev/releases/latest.json serves the new version. CloudFront cached the old one for 0.9.30; invalidate `/releases/latest.json` on distribution EG9IJJTOC56OM.
  7. `gh workflow run "Update the formula" -R lionpal/homebrew-airband`.
  8. Install on each Mac with `<binary> install`.
- **Full check, in this order:**
  1. clippy -D warnings
  2. cargo test --workspace
  3. the stand-ins build (`--features airband-cli/stand-ins`)
  4. `tools/suites.py run`
  5. `scripts/build-apple.sh --mac`
  6. `tools/ui-tests.sh` (needs ≥12 GB free)
  7. `tools/e2e-phone.py`

  Under docs/two-computers.md the PC runs the Rust part.
- **Learned the hard way:**
  - Only one simulator at a time, and check free disk first. Parallel simulators and builds took the Mac mini to load 100+ and 4 GB free, which slowed Charles's live tower (summaries timed out, messages stuck "sending").
  - Never delete the "airband carplay" or "airband check" simulators.
  - The Mac app built from a worktree has the real bundle id and reads his real pairings from the Keychain, so don't launch it.
  - Tests never use his real tower, phone or logins.
  - All UI copy is American English, with no extra subtitles. Never rename labels he chose (YO/LO, YOLO).

## 4. The PC

The lead there is **"pc bb airband two"** on pc-bb. The split is in docs/two-computers.md:
- **PC:** writes core, tower, relay, CLI, Windows, Android and site. It runs the Rust checks and ships the Windows client.
- **Apple lead (now the MacBook Pro):** writes Swift and runs the Apple builds, TestFlight, App Store, Mac packaging and the tower release.

How the two work:
- Handoffs go lead to lead through airband: branch and commit, what changed, what was checked, what's needed. Flag record-shape changes before pushing.
- apps/windows is the PC's; send it rules, not C#.
- **The PC has these in flight for 0.9.31:** route-peer-lines, takeover-answer, sharper-pictures, click-on-desktops, stable-agent-numbers, lan-radio-identity, agent-defaults (including the New agent card record and "Not known" settings), and tool-calls-typed (raw MCP tool calls shown as JSON).
