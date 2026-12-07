# Updating without breaking anyone

The tower (`airband`) updates itself, about once a day. The iPhone and Mac apps update when the App Store gives
them a build, and an App Store build stays on some phones for months. The Windows client updates when he clicks
Update. So a tower, a phone and a client meet in every pairing of versions, and none of them may be cut off by
another updating first.

## The rule

**A tower never stops reading a protocol version that an app build still in use speaks, and every change to a
protocol is additive.**

- What a version of the radio protocol says is only ever added to within that version: a new field is optional
  and passed over by a side that does not know it, a new route is refused as one the tower does not have, a new
  value of an enum is one an older side never receives (docs/protocols.md, "Compatibility", lists each addition and
  what an older side does with it).
- A version leaves a tower's `radio::SPEAKS.oldest` only when no app build that is out speaks it.
  `apps/apple/live-builds.json` lists them, the App Store's and TestFlight's; the core's tests fail when the tower
  no longer reads one (`radio::tests::this_build_reads_a_version_every_live_app_build_speaks`), and the Release
  workflow refuses to name such a release in `latest.json` (`scripts/release-speaks.py`).
- The agent protocol (`airband.agent`) is spoken by the tower's own hooks, which are the same binary, so it moves
  with the tower; an update is still refused when the new build does not read what the hooks running now send.

## How the tower updates itself

`crates/airband-core/src/update.rs` holds the rules, `crates/airband-cli/src/update.rs` and
`crates/airband-cli/src/tower/updates.rs` the rest.

1. **When it looks.** Two to ten minutes after the tower starts, then about once a day (24 hours, moved up to two
   hours either way at random), and within a minute of `airband update now`.
2. **What it reads.** `https://airband.dev/releases/latest.json`, which is not signed and is only a pointer:

       {"version": "0.9.33", "speaks": {"radio": {"oldest": 8, "newest": 9}, "agent": {"oldest": 1, "newest": 1}},
        "rollout": 25}

   `version` and `speaks` are written by the Release workflow. `rollout` is optional and written by hand when it
   is needed (below). A field a tower does not know is passed over, so fields can be added. Beside it, the
   versions taken back are in `releases/pulled.json`, read only when `pulled.json.sig` is the release key's
   signature of it (`scripts/pull-release.sh` makes both); missing, or not signed so, and nothing is taken back.
3. **Whether to take it** (`update::decide`). Only a newer version, never an older one; never a prerelease unless
   one runs; never a version `pulled.json` names; never one that was put in place here before and did not come up; never
   one whose `speaks` is missing; never one whose `speaks.radio` does not read the version each paired phone or
   client last spoke (the tower keeps that per pairing), and never one that does not read the agent protocol
   version its hooks send. Each refusal is said in the log and in `airband update status`, naming the phone.
4. **Checking it.** Its `release.json` must be signed by the release key built into the running tower, and name
   this product and version; the downloaded file's SHA-256 must be the one it names (docs/release-signing.md).
   A build whose key is `unset` never updates itself, and says so. Then the new binary is run once
   (`airband version --json`) and must say its version: one that cannot start here is never put in place.
5. **Waiting.** It is put in place only when no agent is working or waiting on his answer, no radio is on a
   call, and nothing he said is being worked out. Until then the log says what it waits for. A call holds it
   back for a day at most (a phone can stay on one for days, and it picks up again once the tower is back); an
   agent at work, for as long as it works.
6. **Putting it in place.** Each program in `~/.airband/bin` is copied to `<name>.previous`, and the new one is
   moved into its place (on Windows the running one is renamed aside first, and removed the next time the tower
   starts). The tower then exits with code 75, and what keeps it running starts it again from the same path:
   launchd (KeepAlive), systemd (Restart=always), or `airbandw` on Windows (which starts it again after any exit
   but a clean one).
7. **Never bricking.** Before it exits, the tower starts a watcher apart from itself: the binary that was
   running, as `airband.previous update watch`. It waits up to three minutes for the new tower to answer its
   status page as the new version, and for the binary in place to run. If either does not, it puts the previous
   programs back, ends the new tower if it is still running and has it started again (`launchctl kickstart -k`;
   `systemctl --user reset-failed` and `restart`; on Windows `airbandw` starts the restored one), and keeps the
   version as bad in `~/.airband/update.json`: it is not tried again until a newer one comes out.

It updates only the copy `airband install` put in `~/.airband/bin`. One that Homebrew keeps, or a build run from
elsewhere, is left to whatever put it there, and the log says so.

## The switches

- **Off on one computer:** `airband update off` (and `on`), kept in `config.json` as `updates_off`. On by default.
  `airband update status` says whether it is on, what the last look found, and any version never to be tried.
- **Pulling a release:** `scripts/pull-release.sh <version>…`, naming every version pulled so far, on the computer
  that holds the release key; then set `version` in `latest.json` back to the newest good one. No tower installs a pulled version, and a tower running one moves to `version` even though it is older
  (the one way a tower goes back), ahead of any rollout.
- **Giving a release out by degrees:** `rollout` is how many computers in a hundred take it now. Each tower picks
  a number from 0 to 99 once, and takes the release once its number is below `rollout`; raise it to 100, or
  remove it, to give it to everyone.

Setting `version` back and `rollout` are edits to `latest.json` in the bucket (`aws s3 cp …
releases/latest.json`, with its cache-control kept); the next release's workflow writes the file afresh, without
`rollout`. `pulled.json` stays until it is signed again.

## What this does not cover

- A paired phone that has never reached this tower has no version on record, so it cannot be held to; the App
  Store's builds are held to by the Release workflow instead.
- `latest.json` is not signed: whoever holds airband.dev can hold an update back, or name a newer genuine release
  early. They cannot send a tower back to an older one (only the signed `pulled.json` does that), nor make it
  install anything the release key did not sign. They can serve an older signed `pulled.json`, which takes back
  less, never more.
- The phone has no switch for this yet; it is `airband update on|off` on the computer.
