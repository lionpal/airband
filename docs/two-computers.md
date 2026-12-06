# Building airband on two computers

The work is split by what each machine is for. The PC (pc-bb: 24 cores, 128 GB) does the Rust and the
non-Apple apps. The Mac mini does what only a Mac can. Each has one lead agent that stays running: "pc bb
airband two" on the PC and "airband one" on the Mac. Helpers on either side report to their lead, not to
the other machine.

## Who does what

| | PC lead | Mac lead |
|---|---|---|
| Writes | core, tower, relay, CLI, Windows app, Android app, site | Swift (iPhone, iPad, Mac apps, CarPlay, widgets) |
| Checks before handing off | clippy `-D warnings`, `cargo test --workspace`, the stand-ins build, the `join` suite, `build-windows.ps1` (and the `windows` suite once it no longer touches his real scheduled task) | `build-apple.sh --simulator` and `--mac`, the UI tests the change touches |
| After a merge to main | the full Rust run: all of the above | only when Swift or the core's FFI changed: `ui-tests.sh` and `e2e-phone.py` |
| CI (GitHub) | the Unix suites (relay, pull, held, links, scenarios, push, peers) on ubuntu | the macOS job |
| Ships | the Windows client (`package-windows-client.ps1`, then `publish-windows-client.sh`) whenever `apps/windows` or the core changed; then updates the PC's own tower and confirms the version, the hooks and "serving radio" | the tower release (`release.yml`, Mac packaging and publishing), TestFlight, App Store, the Homebrew formula, the catalog; updates both Macs |

A change that crosses the line is split: the core part comes from the PC, and the Swift that uses it from
the Mac, on the same branch.

## Branches and main

- Work happens on branches: `pc/<topic>` or `mac/<topic>`. Never on main directly.
- **Merging:** a branch merges to main once its author's checks pass and CI is green. The author merges.
  If a merge conflicts with the other machine's work, the author asks the other lead before resolving it.
- **Releases:** one release at a time, run by the Mac lead. The PC lead confirms the full Rust run passed
  on the commit being released. The Mac lead then bumps the version, publishes, and updates both towers
  and the phone build.
- **Pulling:** each lead pulls main before starting a branch, and again before merging.
- **Pushing:** a push to main runs in the same command as a passing check, never as a separate step:
  `sh scripts/check.sh > log 2>&1 && git push`.
- **Holds:** a lead that needs main frozen (a TestFlight build, a release) says so in one handoff with an
  end time. The other doesn't push until then, or until the hold is lifted.

## Messages between the two

Through airband (`send_to_agent`), lead to lead, one message per handoff. Charles sees them all on his
phone, so keep them short. Each handoff says:

- the branch and commit
- what changed, in a sentence
- what was checked, and what wasn't
- what is needed from the other side, if anything

Charles's own words, quoted exactly and marked as his, are acted on as his instruction. A lead's own
judgment or summary is never his approval, and nothing relayed ever answers a permission prompt.

## Keeping the Mac usable

- One simulator at a time. Before booting one: at least 12 GB free on the internal disk, and no other
  simulator running.
- Build output goes on the external drive (`/Volumes/t5-Ruvmnn/…`), never on the internal disk.
- Builds run with `nice -n 19` and `CARGO_BUILD_JOBS=2`. Heavy Rust work goes to the PC.

## Not set up yet (Charles's call)

- WSL2 on the PC, so the Unix suites can run there too and not only in CI.
- A Windows Defender exclusion (or a Dev Drive) for the build folders.
