# Updating without breaking anyone

The tower (`airband`) updates itself, within minutes of a release. The iPhone and Mac apps update when the App Store gives
them a build, and an App Store build stays on some phones for months, or for good. The Windows client updates
when he clicks Update. So a tower, a phone and a client meet in every pairing of versions, and none of them may
be cut off by another updating first. From the first App Store build on, every tower airband ever releases talks
to every app build that is still out, and the oldest of those is the floor: app build 1.3 (147), which speaks
`airband.radio/8` and `airband.radio/9`.

147 is already built. Nothing changed in the app's code after it protects it: only what a tower sends does.
What a later app does to read a newer tower's answers ([below](#what-a-later-app-does-with-what-it-does-not-know))
protects the builds after it, and is no excuse for a tower to send 147 what it cannot read.

The general rules for every protocol and every kept file are in docs/protocols.md, "Compatibility". This page
is the radio protocol's, between towers and the apps.

## The rules

1. **Changes stay additive.** A new field is optional, and its absence means "not said", never a guess. No
   field is renamed, retyped, made required or given another meaning; no route a live build uses goes away; an
   answer's shape for a version never changes.
2. **A tower never stops reading a version an app build that is out speaks.** apps/apple/live-builds.json
   lists them. `this_build_reads_a_version_every_live_app_build_speaks` fails when `radio::SPEAKS` no longer
   reads one, and scripts/release-speaks.py refuses such a release. A version leaves `SPEAKS.oldest` only when
   no build in that file speaks it.
3. **A new value goes to a new version, and older versions get the nearest value they have, or nothing.** An
   enum value, a combination of flags, a field that must be read for the rest to be true: anything 147 would
   fail on or misread. Such a change makes the next version of the radio protocol (`SPEAKS.newest`,
   `SCHEMA`), and the tower says it only to a radio that asked in that version: `radio::InVersion` takes each
   answer apart for the version it is in, and for 9 and 8 says the new value as one they have, or leaves it out. Nothing more is "added within 9":
   that was done while 9 was spoken only by TestFlight builds, and 147 closed it. A new optional field may
   still be sent to 9 when 147, passing over it, still shows everything true.
4. **Every enum 147 reads is listed, value by value.** crates/airband-core/src/radio/versions.rs has
   `every_value_since_8` (what 8 has) and `every_value_147_reads` (the rest a tower sends whole). A value
   added to one of them does not build until it is listed there, and it is listed only when 147 can read it;
   otherwise it is rule 3.
5. **The app tolerates what it does not know** (builds after 147): see below.
6. **The agent protocol** (`airband.agent`) is spoken by the tower's own hooks, which are the same binary, so it
   moves with the tower; an update is still refused when the new build does not read what the hooks running now
   send.

## Where a tower answers by version today, and where it does not

`GET feed`, `GET next` and `POST utterance` are answered through `InVersion` (crates/airband-cli/src/tower/http/feed.rs,
crates/airband-cli/src/tower/http/talk.rs), with what 9 added left out for 8. Every other answer is the same
for every version: `GET commands`, `GET`/`PUT settings`, `GET thread/{id}`, `GET clients`, `GET accounts`,
`GET reads`, `POST defaults`, `POST takeover` and the rest, and the notifications a tower seals for a phone
(`Pushed`), which carry no version at all. Before a value 147 cannot read goes into any of those, the route
gets its own `InVersion` (the handler has the version: `Speaking`), or for notifications the tower keeps by
the version each phone last spoke (`reached.rs`).

## What 147 does with what it does not know

147 passes over fields it does not know. It reads a value it does not know as something only here:
`RequestEnded` (as `other`), `AccountProblem` (as `other`) and `ClientKind` (as `other`). Anywhere else, one
value it does not know fails the whole answer it is in: one new value on one message or one agent, and that
computer's chat stops updating on 147 until the tower stops sending it. That is every enum in a feed (a
message's `kind`, `not_read`, `note`; an agent's `state`, `reach`, `taking_over`, a task's `status`,
`team_key`; `reading`, `reads_failed`; a reply's `effect`, `stale_answer`, `undelivered`; an answer's `state`
and `why`), in a transmission (`kind`), in a conversation (`state`), in commands, settings, clients and
accounts, and a notification's `act` (it then shows nothing it can answer).

## What a later app does with what it does not know

From the build after 147, the core reads every answer a tower can grow with crates/airband-core/src/radio/tolerant.rs.
What it writes is unchanged.

| What it does not know | Read as |
|---|---|
| an item of a list: a message, an agent, an answer to what he said, a picture, a file, a link, a task, a turn of a conversation, a command, a setting, a client, an account, an offer of what reads | that item left out; the rest kept, in order |
| an optional part: a message's `not_read`, `note`, `peer`, `ended`, `transfer`, `secret_send`, `call`; an agent's `taking_over`, `team_key`, `folder_key`; a reply's `effect`, `stale_answer`; the feed's `reading`, `reads_failed`; a notice's `who_for`; a command's `kind`, `source` | not said, as from a tower that never sent it |
| a message's or transmission's `kind` | `unjudged`: shown as written, and told as a report |
| an agent's `state` | `idle` |
| an agent's `reach` | `reaches`: his words are sent, and its computer says what came of them |
| why an agent did not get his words | `failed` |
| what came of what he said (`state`) | `taken`: still to come |
| why a stale answer held nothing | `not_held` |
| why no agent was started | `refused` |
| a task's `status` | `todo` |
| a conversation turn's `state` | `working` |
| a file's `kind` | `file` |
| why something that reads failed | `not_set` |
| who an account is | not known, and never taken for another |
| how a command runs | not from here |

Still read strictly, so a new value there is always rule 3: why his words were not delivered (`undelivered`)
and why something he said was refused (`rejected`), where no value is neutral, and a notification's `act`.

## When the app says to update airband on a computer

Only when the two read no version in common and the computer is the older: the tower's `other_version`
refusal says the versions it reads, `radio::wire::OtherVersion::agree` compares them with the app's, and
`schema::Older` becomes `DeskView.update` ("Update airband on <computer>."). An answer the app cannot read is
never that: it is told as an answer that could not be read, and asked for again. The few routes added within 9
that a tower from before them does not have (`POST clients/add`, `GET clients`) say so by a 404, and the
app asks for that computer to be updated for that feature alone.

## How the tower updates itself

`crates/airband-core/src/update.rs` holds the rules, `crates/airband-cli/src/update.rs` and
`crates/airband-cli/src/tower/updates.rs` the rest.

1. **When it looks.** Two to ten minutes after the tower starts, then every quarter hour (moved up to two minutes
   either way at random), and within a minute of `airband update now`, so a fix reaches every computer within
   minutes of its release. It also looks within a minute when another of his computers asks it for something it
   does not know (a `/v1/peer/` route it lacks): that one is newer, and what it asks works only once both run it.
   At most once in ten minutes.
2. **What it reads.** `https://airband.dev/releases/latest.json`, which is not signed and is only a pointer:

       {"version": "0.9.33", "speaks": {"radio": {"oldest": 8, "newest": 9}, "agent": {"oldest": 1, "newest": 1}},
        "rollout": 25}

   `version` and `speaks` are written by the Release workflow. `rollout` is optional and written by hand when it
   is needed (below). A field a tower does not know is passed over, so fields can be added. Beside it, the
   versions taken back are in `https://airband.dev/releases/pulled.json`, read only when `pulled.json.sig` is the release key's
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
   call, and nothing he said is being worked out. Until then the log says what it waits for. A call, an agent
   waiting on his answer and an agent at work each hold it back for ten minutes at most: an agent keeps running
   while the tower restarts (its holder is a process apart), its question is still there after, and a call picks
   up again once the tower is back, while a computer left on an old version is one his fixes do not reach.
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

8. **Seen to go on answering.** A guard, `airband update guard`, runs apart from the tower wherever the system starts
   the tower (`crates/airband-cli/src/update/guard.rs`). The tower starts it and starts it again if it ends. It asks
   the tower `/v1/alive` every five seconds, which is answered only when the tower's state can be held. A tower that
   is there and leaves three asks and a last, longer one unanswered (about 45 seconds; ten minutes for one that has
   not answered since it started) is ended and started again; an ask that failed for any other reason than time is not
   counted. On a Mac a trace of what it was doing is kept in
   `~/.airband/hangs`. The second hang within a day of an update puts the version before it back, as the watcher does,
   and it is never tried again. The guard from before an update stays for that day. The user is told in the chat.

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
