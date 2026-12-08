# Working on airband (for coding agents of any harness)

Read first: `README.md`, `ARCHITECTURE.md`, `docs/protocols.md`, `docs/compatibility.md`, `docs/state.md`.
If a folder `../airband-handoff/` exists next to this checkout, it holds the maintainers' private notes (who is
working on what, open work, rules for their computers): read its `README.md` and `rules.md` before acting, and keep
your own file there current. Never commit anything from it: this repository is public.

## Layout
- `crates/airband-core`: wire types and rules shared by everything (feed, radio and peer protocols, releases).
- `crates/airband-cli`: the `airband` binary: the tower (`src/tower/`), the CLI, adapters for each coding tool.
- `crates/airband-radio`: the client core the apps share (uniffi). `crates/airband-relay`: the relay.
- `crates/airband-io`: HTTP, files, processes. `apps/apple`, `apps/windows`, `apps/android`: the clients.
- `site/`: airband.dev (deploys on push to main). `scripts/`: build, check, release. `tools/`: end-to-end suites.

## Rules
- Work on a branch in a git worktree, never in a checkout another agent uses. Give each worktree its own
  `CARGO_TARGET_DIR`: two worktrees of this repo sharing one silently mix their builds.
- Push to main only in the same command as a passing check:
  `sh scripts/check.sh > check.log 2>&1 && git fetch -q origin && git merge-base --is-ancestor origin/main HEAD && git push -q origin HEAD:main`.
  If main moved, merge it and run the check again. Never merge between the check and the push.
- Never commit anything that describes a maintainer's own setup: machine names, home folders, addresses, bucket
  names, account ids, key paths. Use placeholders in docs.
- Old radios and towers must keep working: a new field in a wire type is optional and added within the current
  protocol version (`crates/airband-core/src/radio/versions.rs` and its tests say what each version may carry).
- Tests use temporary homes; never touch a real `~/.airband` or a running tower.
- Write comments and docs in the existing plain style: say what a thing is and does.
