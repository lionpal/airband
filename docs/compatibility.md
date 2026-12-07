# Old apps, new towers

A tower updates itself. A phone is updated when its owner chooses to, which may be never. So from the first App
Store build on, every tower airband ever releases talks to every app build that is still out, and the oldest
of those is the floor: app build 1.3 (147), which speaks `airband.radio/8` and `airband.radio/9`.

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
