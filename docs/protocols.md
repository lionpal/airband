# Protocols

Four versioned protocols: `airband.agent/1` (agents → tower), `airband.radio/9` (phone ↔ tower),
`airband.relay/1` (how the second one travels sealed) and `airband.peer/1` (one of his towers asking another,
sealed the same way). The first two are plain JSON over HTTP with
`Authorization: Bearer <token>` when sent to the tower's own port. The types are in `crates/airband-core`
and are the source of truth; this page explains them.

Names on the wire are `snake_case`, with these exceptions, each kept as it has always been written: the agent
protocol's `event.type`, `deliver.kind`, `kind` (`needs-you`) and withdrawal reasons (`settled-there`), a
message's `kind` and `note`, and a command's `kind`, `source` and `runs` (`at-computer`) are `kebab-case`;
`form` and `part` of `GET message` are `lowercase`; an HTTP method is `UPPERCASE`. Counts and sizes are
whole numbers that fit in 32 bits (change counts and positions in 64). Ids are strings, each of one kind
(`airband_core::ids`): an agent's, a message's, an utterance's, a team's, a question's.

Two tokens open the tower's port on 127.0.0.1, and only there: on the computer's Tailscale and local network
addresses the tower serves the sealed route alone (see The sealed route). Its own (`token` in
`~/.airband/config.json`) opens everything. A radio's (`radio_token`), which is what a direct pairing link
carries, opens `/v1/radio/` only.

## Compatibility

His phone and his computers are updated on different days (the App Store, TestFlight, Homebrew and the install
script each move on their own), a holder outlives the tower that started it, and the notification extension
can be one build while the app is another. So everything said between long-lived processes and everything kept
on disk says its version, and an older peer keeps working.

What a tower may send the oldest app build that is out, and what an app does with what it does not know, is
docs/compatibility.md.

A version is written `<name>/<number>` (`airband.radio/9`, `airband.kept.choices/1`). A build reads a range
of numbers for each (`airband_core::schema::Speaks`: the oldest it still reads and the newest, which it
writes). What another build said is read once, into one of four answers (`Speaks::read`): a version this build
reads, one older than it reads, one newer, or not this protocol at all. A `schema` field is a
`schema::Schema<P>`, which refuses any other as it is read. Every reader decides from those, never from words.

1. A reader passes over fields it does not know. A new field is optional, and its absence means "not said",
   never a guessed value. Our own catalogue rows are the one place a field nobody reads is refused: under the
   core's tests, so a misspelt field fails where it is written, while a build of before still reads a row
   with fields added since.
2. Anything an older reader would misread is a new version number: a new enum value, a field that becomes
   required, a field whose meaning changes, a route the other side must have. A renamed or newly typed field
   keeps its JSON exactly.
3. A build goes on answering every version from its `oldest` up, each in that version's own shape: the tower
   answers a radio in the version it asked in, and never sends version N something N lacks
   (`radio::InVersion`). What 9 added, and what a radio of 8 gets instead:

   | In `airband.radio/9` | A radio of 8 | A radio of 9 with a tower of 8 |
   |---|---|---|
   | `stops` on a roster entry | not sent | not said: no Stop is offered |
   | `settings`, `archived`, `hidden` on a roster entry; `GET`/`PUT settings`, `POST archive`, `POST hide`, `POST remove` | not sent | no settings are shown; nothing is archived, hidden or removed |
   | `gives_back` on a roster entry, and `POST giveback` | not sent; a radio of 8 does not ask | not said: no give-back is offered |
   | `renames` on a roster entry, and `POST agent/rename` | not sent; a radio of 8 does not ask | not said: no Rename is offered |
   | `takes_over` on a roster entry | not sent | not said: Take over is offered only for an agent with no way in |
   | `effect` on a reply | not sent | not said: `say` and `done` tell what came of it |
   | `reading` in the feed | not sent | a change of what reads is seen by `reads_failed` alone |
   | `log` in the feed | not sent | a chat made again is seen only when `rev` or `seq` goes back |
   | `engine_on` in the feed (added within 9) | not sent | not said: a phone of now reads nothing of it |
   | `POST seen` | it says "on screen" by `heard`, as 8 did, and is answered as before | it says it by `heard`, as 8 did (`OnScreen::of`) |
   | `state` on a pushed `Notice` | ignored | not said: the tile keeps what it had |
   | `asking` on a pushed `Notice` and `withdraw`, and `count` (added within 9) | ignored: no badge; a `count` comes to the app in the background and is not read | not said: the badge counts that computer as last kept |
   | `reads`, `older` on `other_version` | ignored; it reads `speaks` | `speaks` alone is the one version that tower reads |
   | `who_for` on a pushed `Notice` (added within 9) | ignored: it shows `text`, which asks the same in words, and a reply typed under it is words of their own | not said: he is not woken to say who his words are for |
   | `stale_answer` on a reply (added within 9) | not sent | not said: `say` tells him |
   | `ask_all` on a reply (added within 9) | not sent: he picks one agent of `ask` | ignored: he picks one agent of `ask`; his words are still held and asked about |
   | `began_after` on an utterance (added within 9) | not sent by a radio of 8 | ignored: his words are read as before |
   | `recent` on an utterance (added within 9) | not sent by a radio of 8: the tower reads its own chat's last lines | ignored: his words are read as before |
   | `multiple` on a message, `picks` on an utterance (added within 9) | not sent: he picks one answer | not said: he picks one answer; `picks` sent to it are passed over, and `text` says them all |
   | `POST peer` (added within 9) | a radio of 8 does not ask | refused as a route that tower does not have: it cannot be introduced |
   | `POST /v1/radio/clients/add`, `GET /v1/radio/clients`, `POST /v1/radio/clients/me`, `POST /v1/radio/clients/remove` (added within 9) | a radio of 8 does not ask | refused as a route that tower does not have: the client says to update airband on that computer |
   | `peer` on a message, and `GET thread/{id}` (added within 9) | not sent; a radio of 8 does not ask | not said: a message between his computers' agents stays a quiet line, and no conversation opens from it |

4. A radio speaks to each tower the newest version both read (`Link::speaks`). It starts at its own newest;
   a tower that answers `other_version` naming an older version the radio reads is spoken to in that one, and
   the newest is tried again every ten minutes and on each new connection, so a tower that was updated is
   found.
5. With no version in common the answer is a refusal that says which side is older (`schema::Older`; for a
   radio, `other_version` with `older`), and the phone shows "update the app" or "update airband on
   <computer>" from that type (`DeskView.update`). The relay's pull says the same with `older: tower|relay`.
6. A kept file is `{"schema": "airband.kept.<file>/<n>", …}` (`airband_io::kept`). One with no `schema` is the
   shape from before versions, read as version 0, which is today's. One of a version newer than this build
   reads is left exactly as it is and never written over (`Loaded::Newer`), and what this build does instead
   is said where it is read: nothing is chosen, the tile says nothing, the relay refuses the channel's request.
   The tower's database says its version in `pragma user_version`; a tower does not start on a newer one, and
   says why. The hold protocol is `airband.hold/2`, and a line with no version is from before versions. Version 2
   added changing a held agent's setting (`set`, answered `taken` or `not-set` with why) and its settings in
   the status a tower asks for in 2; every other line is still written in 1, so a holder from before 2 still
   takes it, and one asked to change a setting says it does not read 2 (the setting is then shown as not
   changeable until that agent is started again). A ready holder can include `login`, a fingerprint of the
   account it started with. For Codex, the tower compares it with the current login before delivering a turn.
   If the account or workspace changed, or the holder predates the fingerprint, it loads the saved session in
   a new holder first. A turn in progress can finish on its original account. If that account runs out
   after a switch, the tower asks the saved session to continue on the new account. A limit on the current
   account is a failed turn with `account: "usage-limit"`, even when the tool sent it as an answer. The
   pairing link (`schema=airband.pair/1`), the join code and what is said at a meeting (`airband.join/1`), the catalogue document (`airband.catalog/1`, apart from `rev`), a release's signed list of files (`airband.release/1`, docs/release-signing.md) and
   the record a notification carries from the extension to the app (`airband.notice-carry/1`; one with no
   version is read in the keys from before) say theirs too.
7. A release is never made of a tower that cannot answer a live app. `apps/apple/live-builds.json` lists the
   radio versions every app build in the App Store and TestFlight speaks; the core's tests fail when
   `radio::SPEAKS` no longer reads one of them (`this_build_reads_a_version_every_live_app_build_speaks`), the
   Release workflow refuses such a release (`scripts/release-speaks.py`) and writes what it speaks into
   `latest.json` (`speaks: {radio, agent}`, as `airband version --json` prints it), and `airband install`
   refuses a build that cannot read the version a paired phone last spoke. When an app that speaks a new
   version ships, its line in `live-builds.json` changes with it; a version leaves a tower's `oldest` only when
   no live build speaks it. A tower updating itself holds to the same rule from its side (docs/compatibility.md):
   it takes no release whose `speaks` in `latest.json` does not read what each paired phone last spoke.

What cannot be kept for a build that came before versions: an older app or extension finds an object where it
kept a bare list or map (notices, arrived, team colours, the trail, model timings, colours) and starts that
file over; an older tower binary still rewrites `config.json` and drops settings it does not know; an older
relay refuses its own versioned files rather than write over them.

## `airband.agent/1`: agents → tower

Every document an agent sends carries `schema`. One in a version the tower does not read, or with none, is
refused `other_version` with the tower's `speaks`, `reads` and `older`, as on the radio. This version moves
on its own: what a radio is told (`airband.radio/…`) never changes what an agent may say, and a value the radio
protocol gains is not one an agent can say until this one has it too.

`POST /v1/agent/events`, one document per event. Each carries a random `id`, made when the event is: a report sent again after a timeout is the same report, and the tower takes it once.

```json
{
  "schema": "airband.agent/1",
  "agent": {
    "id": "8f2c…",              // stable for the agent's session, unique on this machine
    "harness": "claude-code",   // the id of the tool's row in catalog/tools/, when it has one; the tower has no rules per harness
    "meta": { "branch": "…" },  // anything else worth keeping about the agent; the tower stores and shows it
    "cwd": "/Users/c/shop",     // its last part names the callsign ("shop two")…
    "name": "shop",             // …unless a spoken name is given
    "title": "shop 2",          // the name he gave this session in the harness, if he did: it becomes the callsign
    "pid": 5302,                // when this process dies the agent is dropped
    "deliver": { "kind": "socket", "path": "/tmp/cc-socks/5302.sock", "token": "…" }
  },
  "event": { "type": "said", "text": "…the agent's whole last message…" },
  "via": "hook"                 // how it came to be reported, when the reporter says
}
```

`via: "hook"` says the tool's own hook ran `airband hook`. A tool heard two ways (its hooks and its own server)
is heard through its hooks once they have reported.

| `event.type` | Meaning |
|---|---|
| `checkin` | The agent exists. Every other event also checks it in. |
| `working` | It was given something to do; what it last said is stale and is dropped unheard. |
| `said` | It finished a turn; `text` is what it wrote. Optional `kind`, of the agent protocol's own list (`agent::Attention`): `needs-you` (blocked until answered), `report`, `fyi`, `stalled` or `unjudged`; a `kind` not on it is refused; left out, the tower works it out. `turn` is the tool's own id for the turn this ends, when it has one: a turn heard two ways is taken once. |
| `notice` | It needs him at the keyboard (a login, a prompt the radio cannot answer). `leave: true` says the tool is asking leave there: a request already put to him on the radio is not told of again. |
| `picture` | A picture file on the tower's machine (`path`: PNG, JPEG, GIF or WebP). The tower copies it only with `shown: true`, which means the agent sent it to him, and attaches the copy to the next `said`. A picture file named in the text of a `said` is attached too, when it is in the agent's `cwd` or a temporary folder. |
| `made` | Its tool made something that lives at a web address (`address`, and optionally `title` and `kind`, the id of a row in `catalog/links/`): a pull request, a published page. Shown as a card with the next thing the agent says. |
| `subagent` | It started a subagent (`done: false`) or one finished (`done: true`); `what` says what it is for. Only counted. |
| `tasks` | Its task list changed, for a tool that keeps one (`change`): `{ op: "all", tasks }` the whole list, `{ op: "added", task }`, `{ op: "changed", id, title?, status? }` or `{ op: "removed", id }`. A task is `{ id, title, status }`, `status` being `todo`, `active` or `done`. Shown as how far along it is; nothing is decided from it. |
| `activity` | What it is doing right now (`text`). Tool labels are shown only while it works. With `commentary: true` the words are the agent’s own update to the user and stay in chat quietly. Tool labels send `commentary: false`. A missing flag from an older Antigravity or Codex holder can be matched to the agent’s own words in the session transcript. Neither ends a turn. |
| `model` | The model it runs on and how hard it is set to think (`name`, `effort`), as a person would say them: "Opus 4.7", "high". |
| `commands` | The commands and skills its tool says this session takes (`list`, each `{ name, about, hint? }`), from a tool that lists them for a session (one held through the Agent Client Protocol): when it opens and again when the list changes. Each list replaces the one before. |
| `took` | It has taken in what the tower gave it under `receipt` (a `held` delivery): the messages that delivery carried are marked read. For a tool whose own record does not name the receipt. |
| `stopped` | Its turn is over and it wrote nothing: it was stopped, or had nothing to say. It is waiting from now, as after a `said`. With `why`, the turn failed, and he is told in those words. Optional `ended` says how, when the tool says: `failed`, `interrupted` (he stopped it part way), `disconnected` (the session was taken from under it), or `unsaid` (its record shows it ended and the tool sent no word: the tower found it). Optional `failure` says why it failed, typed, when the tool says by a code its catalogue row names (`failures`): `usage-limit`, `sign-in`, `org-not-allowed`, `on-hold`, `billing`, `bad-request`, `no-model`, `service`, `too-long`, `cloud-credentials` or `unknown` (`airband_core::failure`); `why` is then the tool's own words, if any. Optional `resets` says when the account's allowance comes back, as the tool's adapter read it from the tool's words by its row (`failure_words`): a number, a moment in seconds since 1970 (taken out of `why`), or a string, the tool's own short phrase ("3pm", "in 2 hours"; left in `why`). Every failed turn reaches him, in words made from these (`failure::line`): one with neither words nor code is told its terminal says why. |
| `helpers` | How many helpers it set going in the background are still running (`running`), of the kinds that end by themselves: sent as a turn ends and as each finishes. Their running alone is not work: after its turn has ended it shows at work only while a helper is heard from (one finishing, a subagent's hook, its record written) in the last 15 minutes. |
| `signoff` | It is gone. |

For a queued message, the tower keeps the session and receipt together across a restart.
If the connection drops during delivery, the tool may already have the words. The tower
waits for that receipt and warns after five minutes without confirmation. Time waiting
behind another turn does not count. A receipt confirms delivery. The turn still needs
its own answer or stop, and a later unrelated answer cannot complete a stopped request.

| `deliver.kind` | How the tower gets his reply to the agent |
|---|---|
| `socket` | A socket at `path` on the tower's machine (a named pipe on Windows) that takes his words in the lines the agent's tool reads, after a line showing `token` when it asks for one. What those lines are, and how the session says back what came of each message (with `replies`, the folder the tower's own socket has to be in), is the tool's adapter's to say: a `harness` with no adapter that writes to a socket cannot be reached this way. Claude Code's per-session inbox is one. |
| `command` | Runs `argv` with the message on standard input and `AIRBAND_AGENT_ID` in the environment. |
| `keys` | Types the message into a terminal's `pane` and presses Enter, as the terminal's row in `catalog/terminals/` says. Works for anything in a terminal. |
| `held` | The tower runs this agent and holds its input: his words are written there as his own turn. |
| `harness` | Through the agent's own tool, by `name`, into its `session`: whatever way that tool takes a turn of his into a session already open (Codex's queue, OpenCode's server). The tower's adapter for the tool knows how. |
| none | The agent can be heard but not answered. |

On Windows, the Antigravity CLI adapter uses command delivery to paste a message into the empty input of the terminal that owns the conversation. Take over is a separate action. It resumes the same conversation through ACP once the terminal agent is waiting.

For a session on a shared server, End and Take over apply to the selected session. Codex archives an idle thread to release it and restores its saved record for the holder. OpenCode's terminal integration closes the selected tab and confirms it has gone before the holder resumes it. A chat open in multiple OpenCode terminals must first be closed in all but one for takeover. If the new holder cannot start, the tower asks the original server or terminal to reopen the chat.

### Asking permission

A harness that stops to ask before its agent does something (run a command, write outside the project) can put
the question to him on the radio.

| Call | Body → answer | Meaning |
|---|---|---|
| `POST /v1/agent/permission` | `{ schema, agent, what, detail, question, question_behavior, until, settled_in, call, always }` → `PermissionState` | An optional `always` says the tool also offers to allow this from now on without asking again, and what that would allow, in words that finish "Always allow …" ("\`Bash(npm test:*)\` in this project"); he is offered it as a third answer. An optional `question_behavior` of `nonblocking` lets the agent continue its turn while he answers. A missing field means the question blocks. `what` finishes the words "wants to …" and is shown to him exactly as given: "run \`npm run deploy\`". `detail` is the whole request, for the more-info page. `question`, `{ text, choices, multiple }`, is set when the agent is asking him something through its harness's own asking tool: it is shown as that question with its choices, and whatever he answers is the reply. `multiple: true` lets him pick several of the choices (Claude Code's `multiSelect`, OpenCode's `multiple` or `multiselect`, an ACP form field of `type: "array"`). `until` is when the tool stops waiting and settles the request itself, in seconds since 1970, for a tool that says (`airband report --within <s>`); the tower's wait never runs past it, one that comes after it is not put to him, and an answer after it does nothing. `call`, `{ server?, tool, input }`, is the call itself, typed, when the tool's row has no words of its own for it (a tool from a server, one the row does not know): the tower carries it to the radios, which draw it as the call it is; `what` and `detail` then say it in `airband_core::tool_call`'s words, never as JSON. `settled_in`, `{ record, tool, input }`, is where a tool that also shows its own prompt writes down how the call came out (Claude Code: the transcript of the agent that made the call); the tower watches it while the request is open, so one settled at the tool (answered at its keyboard, or refused by the tool itself) is closed on the phone however the hook that asked ended, and says which. |
| `GET /v1/agent/permission/{id}?wait=<s>` | → `PermissionState` | Held open up to `wait` seconds (25 at most) or until he answers. |
| `DELETE /v1/agent/permission/{id}?why=<unanswered\|settled-there\|ran-out\|refused-by-tool\|tool-lost>` | | The harness has stopped waiting: no answer came in time and it asks at its keyboard (`unanswered`, the default), the tool says the request was settled there (`settled-there`), the time the tool gave it (`until`) ran out (`ran-out`), the tool refused it itself by its own rules, with nobody's answer (`refused-by-tool`), or the tool could no longer be heard while the request was on his phone, so whether it still waits is not known (`tool-lost`). The card closes and says which; the notification a phone was woken with for it stays, and an answer from it does nothing. |

`PermissionState` is `{ id, state, message, wait_seconds, picked, always }`:

| `state` | The harness should |
|---|---|
| `pending` | Ask again, for `wait_seconds` in all, then withdraw the request and ask in its own way. |
| `allow` | Go ahead. With `always` (only for a request that offered it), he allowed it from now on: answer with the tool's own answer for that. |
| `deny` | Refuse. `message` is his own words if he gave any; pass them to the agent. For a `question` with `multiple`, `picked` lists the choices he picked, in the order they were offered (`message` says them comma-separated); left out when he answered in words. |
| `nobody` | Ask in its own way now: it was not put to him, because putting requests to him is turned off (`permission_wait` is 0), no radio is there (one unheard from for 60 seconds is gone) and no phone can be woken, the agent could not be put on the radio, or the time its tool gave (`until`) was over before it came. |
| `gone` | The same: the tower no longer knows the request. |

The rules are the tower's and hold for every harness. Only he can turn `pending` into `allow`, and waiting
never becomes a yes. Only an utterance whose `re` is the request answers it; a "yes" said to anyone else
answers nothing. The Allow and Deny buttons send `Act::Verdict` (see "What he says"), which the tower takes
without reading. Words of his own are read by a model: a plain yes to exactly what was asked allows it; a no, a condition or another instruction refuses it and
goes back as `message`; words that settle nothing, or no answer from the model, leave it `pending` and he is
told it needs a yes or a no. The message for a request carries `permission: true`, and a client offers its two
answers only.

A request is over the moment nothing waits on it any more, and its line is sent to every radio again at once
(its `rev` moves on): he answered it (on which kind of client, when that client said), it was settled at the
computer or refused by the tool itself, the harness stopped waiting (it asks at its keyboard, the time its tool
gave it ran out, its tool could no longer be heard, or it stopped asking after the request for 60 seconds), the
agent asked something newer, the agent ended, or the tower restarted. The tower looks for requests nobody waits on
every second. The line then carries `ended` (see "The feed"), offers no answers and is never `open`. An answer to
it after that, from a card or a notification that had not caught up, allows and refuses nothing: the reply has
`request_over`, which a client tells as news, not as a failure.

### Asking an agent on another computer

What `airband send`, `airband task`, `airband cancel`, `airband peers` and `airband mcp` call, with the tower's
own token. The tower names the sender from `from`: the id a holder gave it (`held`, from `AIRBAND_HELD_ID`), the
id its delivery command runs with (`agent`, from `AIRBAND_AGENT_ID`), or a process it runs under (`ancestors`)
that is a session's own; one it knows by none is refused (`unknown_sender`). The hop is the tower's to say, never
the sender's (see `airband.peer/1`).

| Route | Body → answer | |
|---|---|---|
| `POST /v1/agent/send` | `{ from, to: { computer, agent }, text?, thread?, send_now?, start?, start_as?, files?, reason?, secret? }` → `TaskView` | `start: true` (`start_agent`, `airband send --start`) asks for a new agent in the team or folder `to.agent` names (or the asking agent's own team when `to.computer` and `to.agent` are empty on this computer), with optional `start_as: { tool?, model?, effort?, name? }`; the tower sets `start_as.bypass` strictly from its own record of whether the asking agent runs in its tool's widest permission mode. Answered at once with the task: `{ id, to, thread, state, reply?, note, send_now_hint? }`, `state` as A2A writes it (`TASK_STATE_SUBMITTED` …), `note` `{ refused?, waiting?, agent?, hop }`. A refusal before anything went (`off`, `cannot_interrupt`, `hop_limit`, `paused`, `no_such_computer`, `unknown_sender`, `unreachable`, `other_version`) is a task `TASK_STATE_REJECTED` with `note.refused`. `to.computer` may be this computer (delivered here, by this tower, under the same rules) or empty: the one agent of that name on any computer (or this computer when `start: true`). A name no agent, or more than one, answers to is refused `no_such_agent` or `several`, with `names` as `<computer>/<agent>`, and nothing is sent. |
| `POST /v1/agent/answer-files` | `{ from, files: [path] }` → `{ said: "taken", files: [outcome] }`, `{ said: "no_task" }` or `{ said: "unknown_sender" }` | Files to go back with the answer the agent is writing to another agent's task (`attach_to_answer`): they go when its turn ends. Each outcome as for `/v1/agent/share`; a file from where his secrets live is `private` here, always (it goes only by `send` with a reason, below). |
| `GET /v1/agent/peers` | → `{ off, computers: [{ name, here?, agents? }] }` | This computer first (`here: true`) and its agents, then each linked computer and its agents, as its cards say (`agents` is left out for one that did not answer). Off, this computer is not listed. |
| `POST /v1/agent/caller` | `{ held?, agent?, ancestors? }` → boolean | Whether the local command runs inside an agent the tower knows. The terminal checks before speaking as the user. |
| `POST /v1/agent/managed` | `{ held?, agent?, ancestors? }` → boolean | Whether the session is one the tower runs (`held`) or one an agent defined in memory runs in. `airband mcp` lists the engine's tools only then; a tower without this route (404) is taken as yes, as every session had them before. |
| `POST /v1/agent/agents` | `{ held?, agent?, ancestors? }` (the agent asking) → `{ off, send_now_hint?, computers: [{ name, here?, agents? }] }` | The same, as the agent asking sees it: itself left out of this computer's agents. |
| `GET /v1/agent/task/{id}?wait=<s>` | → `TaskView` | Held open up to `wait` seconds (25 at most) until the task changes. A task whose end was read here is not also delivered to the asking agent. |
| `DELETE /v1/agent/task/{id}` | → `TaskView` | `CancelTask` on the other computer. |
| `POST /v1/agent/manage` | `{ from, to: { computer, agent }, action, name? }` → `{ "managed": "done", agent, callsign, action }` or `{ "managed": "refused", why }` | Stop, end, archive, unarchive, hide, unhide, remove, rename, or restart another agent (`manage_agent`) on this computer or a linked computer. Refuses self-termination and enforces worker isolation; terminal sessions are never ended by `end`/`remove`. |
| `POST /v1/agent/mcp/tools` | `{ held?, agent?, ancestors? }` → `{ tools: [...] }` | MCP tool listing served directly by the running tower so long-lived sessions see newly added tools and schema updates after a tower update without restarting. |
| `POST /v1/agent/mcp/call` | `{ from, name, arguments }` → `{ text, is_error }` | MCP tool execution run by the running tower on behalf of the calling session (`airband mcp` falls back to its local handlers if the tower is older and answers 404). |
| `POST /v1/agent/mcp/claim` | `{ agent, ancestors, name, arguments }` → `null` | Short-lived, single-use sender claim recorded by a multi-conversation harness's pre-tool hook so the matching `POST /v1/agent/mcp/call` from that daemon's shared `airband mcp` child resolves its calling session (fails closed if ambiguous). |
| `POST /v1/agent/move` | `{ from: { computer, agent }, workspace?, into? }` → `{ "moved": "here", agent, callsign, folder, work? }` or `{ "moved": "not_moved", why, ended? }` | Bring a session here from another computer (`airband move`, `move_session`): answered once it runs here, or with why not, in a sentence for him. `ended` says it had ended there by then, so it runs nowhere and `why` says how to carry it on. See "Moving a session" below. |

`files` (at most 8, each a whole path or one from the agent's folder) go with a message by the rules for sending
him a file (`/v1/agent/share`), and `text` may then be left out (neither is refused `empty`). Each file may be at
most 600 MB (refused `file` with `why: "too_large"`) and all of them together 1 GiB (refused `too_much`, with
`{ bytes, most }`); one that is not there or too many is refused `file` with `{ file, why }`, and nothing is sent.

For ordinary files such as screenshots, use `send_to_agent` with `files` alone. Files sent between computers
are encrypted in either case. Mark sensitive content with `secret: true` and give a `reason` for the user.
Leaving the flag off never bypasses the checks on where the files come from.

One call can send the same message to several agents: `send_to_agent` with `to_all`, a list of up to 50
addresses, with or without `to`. Each agent gets it as a task and a conversation of its own, all sent at once,
and the answer lists `sent` (each `to`, `id` and `thread`) and, when any did not go, `failed` (each `to` and
`error`). `thread` goes only with a message to one agent.

A **secret transfer** is one that names a file from where his keys and secrets live (a dotfile or hidden folder,
his Library or AppData, a keychain, `*.pem`, `*.key`, `*.p8`, `*.p12`, `*.pfx`, `*.token`), or one the agent marks
`secret: true` itself. Without a `reason` it is refused: `file` with `why: "private"` naming the secret file, or
`needs_reason` for files marked secret. With one, the task waits (`note.waiting: "approval"`) on one card on his
phone for the whole transfer (`Message::secret_send`): each file's name, size and SHA-256, the agent sending
them, the computer and agent they go to, the reason, and whether the agent marked them. Only his Allow on that
card lets them go: once, those bytes in that order, to that agent, within 10 minutes. Denied or over, the task
ends `TASK_STATE_REJECTED` with `refused: "not_approved"`. An agent may forward an original image or video the user
attached to that chat, once the upload is complete. The tower checks the recipient, the original file and its
media type. Other files in airband's own folder remain private. An answer's files
(`answer-files`) are never secret.

The agent the message is for is given each file's path on its computer, in a folder of the task's own
(`~/.airband/inbox/<task>/`), kept for its owner alone (mode 600; a secret one also with an access list of the
owner alone on Windows); a secret file's contents are never put in the words. Every message or answer that
carried files is a line in his chat with `Message::transfer`: `{ from, to, count, files?: [{ name, bytes, kind
}], secret?, answer? }`, where a secret transfer has no `files`, only its `count`. The log says each file by a
hash of its name, salted afresh each time the tower starts, and its size. A task read here lists the paths its
answer's files were kept at (`files`).

### Sending him files

An agent sends him a file on purpose with `send_to_user`, a tool of `airband mcp`, which airband puts in every
coding tool it is set up for (below, under `airband.peer/1`, for where); an agent driven over the Agent Client
Protocol does it by the protocol's own content blocks (`image`, `resource_link` to a `file://` address,
`resource`) in an `agent_message_chunk`, which its holder sends the same way. The sender is named as for
`/v1/agent/send`. A file is named by a whole path, or one from the agent's folder.

The tool takes `files` and `caption`. Unknown arguments are refused so a misspelled caption cannot be
silently lost. A caption sent on its own goes with any files still waiting for words from that agent.
If the wait expires, a picture or video has no words and other files are shown by name. Neither needs a summary.

| Route | Body → answer | |
|---|---|---|
| `POST /v1/agent/share` | `{ from, files: [path], caption? }` → `{ said: "taken", files: [outcome], goes }` or `{ said: "unknown_sender" }` | Each outcome, in order: `{ as: "picture" }`, `{ as: "video" }`, `{ as: "file" }`, or `{ as: "refused", why }` with `why` one of `not_there`, `private`, `too_large`, `too_many` (8 at most), `unreadable`. `goes`: `now` (a caption was given: a line of its own with those words), `with_next_message` (with the next thing the agent says or asks; alone, by the files' names, if it says nothing for 60 seconds or ends its turn with nothing said), `nothing`. |

What may be sent is one rule: a file, by its real path (links and `..` followed), that is not where his keys
live. Never a dotfile (a name starting with `.`, as `.env` or `.netrc`, by the name given or the file it really
is), anything inside a hidden folder of his home folder (`~/.ssh`, `~/.aws`, `~/.config`, `~/.airband`), his
`~/Library` or `~/AppData` (the system's temporary folder is not, where it sits in one), or airband's own folder.
A picture is kept as a picture is (a small JPEG); a video and any other file are copied into the tower's
attachments folder under a new id, so what he is shown is what was sent; a video is shown by its first frame. The
tower's log has how many and how large, never a name or a path.

### The engine, and questions put to the user on purpose

What the `engine`, `run_agent`, `publish_event`, `recall`, `ask_user` and `get_answer` tools of `airband mcp` call,
and `airband engine`, with the tower's own token (docs/design/agents.md). The tools are always listed, and the tower
always runs the agents in memory that the user allowed. The sender is named as for
`/v1/agent/send`. Agents are not made through a route: an agent writes `agents/<name>.md` in the memory folder
with its file tools, and the tower puts each new or changed version to the user on a card.

| Route | Body → answer | |
|---|---|---|
| `GET /v1/agent/engine` | → `{ on, memory, agents, events, skipped?, reach? }` | `reach`: what each coding tool on this computer can reach, `{ harness, servers }`, by the names of the MCP servers in its own settings (names only, never their commands or keys), but airband's own. `memory` is the memory folder on this computer. Each agent: `{ name, path, state, why?, holder?, agent?, reports_to?, manages?, harness?, model?, computers?, may?, asks?, never?, triggers }`; `computers` the ones that may run it, its home first; `may` and `asks` lists of words; `never` a list of `{ says, kept? }`, `kept` when airband keeps it from the tools that line names, `state` one of `broken`, `asking`, `refused`, `paused`, `here`, `elsewhere`; each trigger with `next?` and its 5 newest runs, newest first: `{ id, schedule, at, state, ended?, agent?, said?, why? }`, `state` one of `waiting`, `running`, `done`, `quiet`, `skipped`, `failed`. `events`: the 20 newest, newest first. |
| `POST /v1/agent/engine/run` | `{ name, prompt?, from? }` → `{ ran: "started", run }` or `{ ran: "refused", why }` | Runs an agent this computer holds now, with `prompt`, as its trigger for being asked (`when: { kind: "on", topic: "(asked)" }`). Refused while its last run has not ended, or when another computer holds it (`why` names it). |
| `POST /v1/agent/engine/worker` | `{ name, file?, from }` → `{ set: "done", path }` or `{ set: "refused", why }` | From any agent defined in memory: writes the whole `file` of the worker `name` (its `reports_to` naming the asker) into memory as allowed, or with no `file` removes it. Refused for the asker's own file, an agent that reports to another or to nobody, and any agent the asker does not manage. Each is a quiet line in his chat and an `agent.allowed` event. |
| `POST /v1/agent/engine/finish` | `{ name, why, from }` → `{ set: "done", path }` or `{ set: "refused", why }` | The job of the agent defined in memory `name` is done: asked by that agent's own session, or by the session of the agent it reports to; refused for anyone else, and without `why`. Its file moves to the finished folder in memory (`path`), its triggers stop, and the user's chat says "`name` is done: `why`". An `agent.finished` event. Moved back to the agents folder unchanged, it runs again as allowed. |
| `POST /v1/agent/event` | `{ topic, text?, from? }` → `{ published: "done", event }` or `{ published: "refused", why }` | `event` is `{ id, topic, text, from, at }`; `from` is `<computer>/<agent>` (the agent's name in memory when it is one's session), or `<computer>` from the command line. A topic is words of letters, digits, `-` and `_` joined by dots. Shared events are kept three days on every computer and handed to each trigger here whose `on` matches it, unless the trigger's agent published it. The tower publishes `run.done` (with what the agent said) and `agent.allowed` and, for an agent that reports to another, `needs.<lead>` (what only the user could act on, which runs the lead at once) and `reports.<lead>` (its other reports, which wait for the lead's next run), `<lead>` being the lead's name as a topic word (`shops-lead`). A stopped run is skipped. The tower keeps an agent’s `run.failed` in local history only. A worker’s lead gets the failure once through `needs.<lead>`. |
| `POST /v1/agent/recall` | `{ query, most? }` → `{ found: [{ path, text, at }], memory }` | Full-text search of memory, best first, each with the passage that matched, then events whose topic or words have any of the words (`path` `event:<topic>`). |
| `POST /v1/agent/ask` | `{ from, question, detail?, options?, hours? }` → `Question` | A card on his phone: `options` (up to 4, 28 characters at most each) as buttons, else he answers in words; `detail` shown whole beneath. Open for `hours` (12 unless given, 24 at most). Answered at once with `{ id, state: "waiting", agent, question, … }`, or `state: "not_asked"` with `why`; from an agent that reports to another, the question goes to that one on `needs.<lead>` instead, and `why` says so. His answer goes to the agent that asked as a message naming the question's id. |
| `GET /v1/agent/ask/{id}` | → `Question` | Where it stands (`waiting`, `answered`, `unanswered`, `not_asked`), with `answer` as he gave it and `answered` (seconds since 1970). Kept a month. |
| `POST /v1/agent/org` | `{ from, team?, org? }` → `{ status: "ok", org, updated }` or `{ status: "refused", why }` | Read a team's org, roles, and communication policy (`org` omitted), or update it (`org` set; allowed only for top-level agents that can reach the user directly and have no manager). Stored in synced memory as `org/<team>.json`. |
| `POST /v1/agent/decide` | `{ from, id, allow?, answer?, picks? }` → `{ status: "done", message }` or `{ status: "refused", why }` | Settle a worker agent's pending tool question or approval request on behalf of its designated manager (or a top-level lead in the team). Refuses self-approval, non-managers, agent-definition cards, and secret file transfers. |

### Putting another harness on the radio

- No code: `airband report --id "$SESSION" --harness codex --terminal tmux --pane "$TMUX_PANE" said "$LAST_MESSAGE"`, from
  whatever the harness can run. `… permission "run \`$COMMAND\`"` waits for him and exits 0 for yes, 1 for no
  (his reason on standard output), 2 for no answer.
- An adapter: a folder of its own in `crates/airband-cli/src/adapters/tools/` beside the tool's row in `catalog/tools/`, registered by two lines in that folder's `mod.rs` (its `mod` and its entry in `HARNESSES`), selected as `airband hook <harness>`.

A hook that runs with `AIRBAND_HELD` or `AIRBAND_HELD_ID` set belongs to an agent the tower runs: `airband hook`
reports it with `deliver.kind` `held`, under the id in `AIRBAND_HELD_ID` when there is one.

## `airband.radio/9`: radio ↔ tower

The radio always asks; the tower never calls the phone. All under `/v1/radio/`. Every route, with the types of
its query, body and answer, is one `Endpoint` in `airband_core::radio::wire::at`, and both ends use those
types. A 200 carries the route's answer and nothing else; "nothing to say back" is `Done` (`{}`). A refusal is a
4xx whose body is a `Refusal`: `{ refusal: "told", reason }` (words for him), `bad_ask` (the request itself
was wrong, such as a query value that is not a number), `other_version` (`speaks`, the version the tower
writes; `reads`, `{ oldest, newest }`, every version it reads; `older`, `asker` or `answerer`, the side to be
updated, left out when that is not known; a tower before `airband.radio/9` says only `speaks`),
`too_big`, `gone`, `not_allowed` (403: only a radio may ask this, or only the tower's own reporters),
`not_paired` (401: the token opens nothing on this computer, and the phone must be paired again), or `not_now` (with a `reason`: it could not be done just now, and the same
request is sent again in a moment, with status 503). A reader goes by `refusal`, never by the status, and a 200
never carries an error. Every request a radio makes says which version it speaks: straight to the tower in the
`x-airband-schema` header, through the relay in the sealed request's `schema`. One that says another version, or
none, or that this tower cannot read (a method it does not know), is answered `other_version` (426) and goes no
further. A radio speaks to each tower the newest version both read (`Link::speaks`): it starts at its own
newest, and a tower that refuses it but reads an older one the radio reads is spoken to in that one, and asked
in the newest again ten minutes later. The tower answers each request in the version it was asked in, leaving
out what that version lacks. With no version in common the phone shows which to update, the app or airband on
that computer, from `older` (`DeskUpdate`), never from words. A token that opens nothing is answered 401
`not_paired`. A radio names itself in the
`x-airband-radio` header so the tower can keep its place in a call apart from another radio's; for a sealed
request the tower uses the pairing's channel (`Keys::channel`).

Call mode, one spoken transmission at a time:

| Call | Body → answer | Meaning |
|---|---|---|
| `GET /v1/radio/next` | → `Transmission`, or `null` when nothing is waiting | Held open up to 25 s. Answered only for a radio that says it is on a call (see `POST presence`). A transmission is words: the radio says them with the voice he chose on it, and the tower makes no sound. `joined=true` on the first request after he turns reading aloud on: what was said more than ten minutes before is left for the chat. `have={id}` is the last transmission the radio got: if the tower handed it another since, in an answer that never arrived, it hands that one over again. A transmission's `say` is who said it, then the line; `words` is the line alone (empty from an older tower). |
| `POST /v1/radio/heard` | `{ id }` → `Done` | That transmission was spoken to the end. Only now is it off the queue. It means only that: a radio of `airband.radio/9` says what is on its screen with `POST seen`. (A radio of 8 also sent `heard` for each line on screen that was not his and did not wait on him, while not on a call; a tower answers that as it always did.) |
| `POST /v1/radio/seen` | `Seen` `{ ids }` → `Done` | New in `airband.radio/9`. These lines are on screen in front of him now: every one, whatever it is. The tower decides what that does: a line that is not a question (`rules::seen_is_read`) and still waits to be read out leaves the queue as `seen` on that radio (its notifications on his devices stay where they are); a question still waits on his answer. From a radio on a call it does nothing: the call reads it out. Unknown ids are passed over. It never moves what the call is on. |
| `POST /v1/radio/unheard` | `{ id, why }` → `Done` | It was handed over and no sound came of it. It goes back in the queue, and that radio is handed nothing for a minute. |
| `POST /v1/radio/presence` | `Presence` `{ on_call, showing_chat }` | Where the radio stands: reading aloud on or off, the chat in front of him or not. Sent when either changes, and every quarter of a minute while the radio has nothing else to ask (the microphone is open). Every other request says the same: in the sealed request's `presence`, or for a radio paired directly in the header `x-airband-presence`. The tower infers none of it from which requests a radio makes. A radio it has not heard from for 60 s is gone. |
| `POST /v1/radio/utterance` | `Utterance` → `Outcome` | What he said. Chat mode sends through it too. Answered at once: `{ state: "taken" }`. See "What he says". |
| `POST /v1/radio/ready` | → `{ waiting }` | Free for the next transmission. Something it took and said nothing about goes back in the queue. |

```json
{ "id": "9a41…", "agent": "8f2c…", "callsign": "shop two", "kind": "needs-you", "say": "Shop two. The checker passes…", "waiting": 2 }
```

One transmission is out at a time; questions go before reports, then the oldest first
(`rules::reading_order`); each agent has at most one message waiting (its latest). A transmission that was taken but never `heard` is offered again.

An `Utterance` is `{ text, id, re, scope, label, attachments, others }`. `id` is random and the same on every
retry: the tower takes each id once. `re` is the message he is answering, when he picked one. `scope` is the
room he was in (the team's id). `label` is the button's words when it is a quick message. `attachments` are
ids of files sent with `POST attachment`. `others` are the agents on his screen that another of his computers
has, each `{ id, callsign, group, team, badge, said, ago }`. `to` is the agents he picked on his screen, by id;
`act` is what a button did (see "What he says"); `answers` is the id of the `question` it answers. `picks`, added within `airband.radio/9`, are the positions of the answers he marked of a message with `multiple`; `text` is then their words, comma-separated, which is what the chat shows and what a tower that does not read `picks` passes on. `spoken: true` says he said it aloud: for one agent, a model reads whether it asks for one of that agent's commands that run from here (`GET commands`), and the agent is then given `/name` and what he said it takes. Typed words are passed on as they are. `began_after`, added within `airband.radio/9`, is `{ message, agent }`: the newest message an agent wrote him in the chat he was looking at when he began these words (his first keystroke in an empty box, or the moment the microphone opened); what came while he wrote does not count. It is sent only when the tower has to work out who his words are for. `recent`, added within `airband.radio/9`, is the last lines (up to eight) of the chat he was looking at, across every computer his screen shows, oldest first, each `{ agent?, his?, to?, said, ago }`: who said it by id (or `his` with the agents it went to), its short words, and how many seconds before he spoke. Not routine lines, not lines between agents. It goes on the same terms as `began_after`.

A `Reply` is `{ say, done, listen, ask, ask_all, elsewhere, question, undelivered, request_over, pending, settles, effect, stale_answer }`.
`done` and `request_over` are one state (`Came`): at most one is set. `done` says that what he asked was done whole and
`say` only confirms it: a radio with a screen already shows his words in the chat, so it shows `say` only when
`done` is not set. `say` is spoken back and `listen` asks for the
microphone again. `ask` lists the agents his words could be for when the tower could not tell. `ask_all`, added within
`airband.radio/9`, says the tower read them as for every agent in `ask` and held them to check, because he did not
call on those agents together outright (the routing model's typed `outright` answer): the radio offers to send them
to all of these, beside picking one. Words he did call on several with (everyone, or a team by its name) go to them
without asking. `elsewhere` is the id of one
of `others`: the radio sends his words to that computer. `question` is the id of something the tower asked
him back ("Which project is that for?"); what he says next carries it as `answers`. `undelivered` says, by kind,
that his words did not reach everyone they were for: `{ "why": "missed", "missed": [{ agent, why }] }` with `why`
`no_way_in`, `gone`, `failed`, `turned_away` (its tool took them, then held them at his computer and they were
not let in there, or it refused or dropped them) or `untold` (the tower restarted before that tool said) for each
agent that did not get them, or `{ "why": "nobody_running" }`,
`{ "why": "files" }`, `{ "why": "team_gone" }`. A radio keeps such words in the chat as not delivered until he
sends them again (under a new id: an id the tower has answered is answered the same way again) or lets them go.
`request_over` says his words answered a request for leave that had already ended: nothing was allowed or refused,
and `say` tells him so. `pending` lists, by id, agents whose tool took his words and has yet to say whether it lets
them in (it may hold them at his computer until he lets them in there): the radio keeps the message, handed over
and never sent again, until the tower answers the same utterance again (in `answers`, or asked again) with none
left there. `settles` is the id of a "Who is that for?" of the tower's (an earlier `question`) that these words
answered: the words he was asked it about went with them, and the radio lets go of the copy it kept as not
delivered. `effect`, new in `airband.radio/9`, is what came of it as data, for whatever reads the answer without
reading `say` (`radio::Effect`): `{ "effect": "sent", to }` with the agents his words went to by id, `leave` with
`allow`, `answered`, `needs_yes_or_no`, `nobody_stopped`, `launching`, or `not_launched` with `why`. Left out
when nothing came of it that it names, and for a radio of 8. `stale_answer`, added within `airband.radio/9`, says
that an agent picked with no words in answer to a "Who is that for?" (`answers`) found its words no longer held,
so nothing was sent: `{ question, why }`, `why` being `sent` (an earlier answer sent them, in the app or from a
notification), `let_go` (an earlier answer settled it without them: new words of his, or a button) or `not_held`
(the tower holds nothing under that id: let go after newer questions, or it started again since; whether they
went is not known). Left out for a radio of 8.

Chat mode and the rest:

| Call | Body → answer | Meaning |
|---|---|---|
| `GET /v1/radio/feed?since=<rev>&wait=<s>` | `FeedQuery` → `Feed` | Every line new or changed after change count `since`, oldest change first; pass `rev` back next time. `since=0` gets the newest lines. `team=<id>` or `agent=<id>` narrows it to one team or one agent. `after=<seq>` with no `since`: the lines added after that position. Held open up to `wait` seconds, 25 at most. `roster=<roster_rev>`: also answer when the roster changes. `answers` holds what came of things this radio said (see "What he says"); one arriving ends the wait too. `limit=<n>`: at most that many lines. A query value that is not a number is refused (`bad_ask`). |
| `GET /v1/radio/search?q=<words>&limit=<n>` | `SearchQuery` → `{ messages }` | Added within `airband.radio/9`. The lines the computer keeps with those words in them, in any case, newest first, 50 at most: the lines of agents that have ended too. Only what he said and what agents said to him (0.9.118 on): a line between agents, or one of kind `fyi`, is left out. A line whose short version does not hold the words carries the part of what was written that does. A tower from before it answers `404`, and the radio searches the lines it keeps itself. |
| `GET /v1/radio/around?id=<message>` | `AroundQuery` → `{ messages }`, or `gone` | Added within `airband.radio/9`. That line and up to 15 of its agent's lines on either side of it, oldest first: what a radio loads to open a chat at a line found by search without loading everything since. |
| `GET /v1/radio/media?agent=<id>&limit=<n>` | `MediaQuery` → `{ messages }` | Added within `airband.radio/9`. Every message in that agent's chat carrying pictures, videos, or files, newest first, 200 at most: backs the shared media gallery beyond the feed window. A tower from before it answers `404`, and the radio falls back to the lines it keeps itself. |
| `GET /v1/radio/thread/{id}` | → `{ id, turns: [{ id, task, at, from: { computer, agent }, to: { computer, agent }, answer?, text, state }] }`, or `gone` | Added within `airband.radio/9`. A conversation between agents on his computers (`peer.thread` on a message), as much as this computer was part of: each message whose line its chat has, oldest first, with who sent it to whom, its words whole, and where its task stands now (`state`: `waiting`, `working`, `done`, `failed`, `stopped`, `turned_down`). The same message has the same `id` and `task` on both computers, so a radio asks each that has the conversation and puts them together. `gone` when this computer has none of it (it was started again since). |
| `GET /v1/radio/message/{id}?form=detail\|full\|spoken` | `{ text }` | The fuller spoken version, exactly what the agent wrote, or (`spoken`) the whole message as it is read aloud, for the radio to say in the voice he chose on it. `part=asked`: its line as a call reads it, who said it in front of the chat's words and nothing after; the answer also carries the two parts apart, `asked: { from, words }` (left out by an older tower). |
| `GET /v1/radio/picture/{id}?from=<byte>` | `{ data, next, done }` | One part (120 KB at most, base64) of a picture's kept copy. |
| `GET /v1/radio/video/{id}?from=<byte>` | `{ data, next, done }`, or a refusal | One part (120 KB at most, base64) of a video he attached, by the id in its picture's `video`; `gone` once it was cleared away. New in `airband.radio/9`. |
| `GET /v1/radio/file/{id}?from=<byte>` | `{ data, next, done }`, or a refusal | One part of a file an agent sent him, by its `id` in a message's `files`, as a video's parts go; `gone` once it was cleared away. New within `airband.radio/9`. |
| `POST /v1/radio/attachment` | `{ id, name, from, data, total }` → `{ next }`, or a refusal | One part of a file he is attaching, of any kind, 120 KB at most. `total` is how long the whole file is, 600 MB at most (`radio::rules::ATTACHMENT_MOST`); the parts may come in any order, several at once, and `next` says how much of the file is whole from its start. |
| `POST /v1/radio/dismiss` | `{ message }` → `Done`, or a refusal | He does not mean to answer this question. It stops being open. The agent is told nothing. |
| `POST /v1/radio/unsend` | `{ message }` → `Done`, or a refusal | Take back something he said that is still `queued`. |
| `POST /v1/radio/taken` | `{ callsigns, teams?, later?, since? }` → `Done` | The names agents go by on his other computers, as his radio shows them ("shop 1"): `callsigns` on those before this one in his list, `later` (added within `airband.radio/9`) on those after it. No new number here is one of them. `since` (added within 9) is `[{ callsign, agent, at }]`, when each numbered agent there was given its number (its roster's `numbered_at`): of two agents given the same number before either computer knew of the other, the one given it first keeps it (the lower `agent` id when it is the same millisecond), and the other moves to the next free number; a name of its own there beats a number here. A number there with no `since` is from a tower from before it, and then the later computer's agent moves, as before. An agent he put away is left out: its number is free for a new one. A radio from before `later` tells only the later of two computers, its `callsigns`, and the tower moves its own agent with one of them to the next free number. `teams` (added within `airband.radio/9`, left out when empty) is `[{ name, key }]`, the teams on those computers with which project each is (a team key, below): a team here with the same key is the same team and may keep the same name; one with another key takes another name. A radio that does not send it has every name counted as taken, as before. |
| `POST /v1/radio/teams` | `{ teams?: [{ key, name?, colour?, at }], moves?: [{ from, to, agent?, at }] }` → `Done` | New in `airband.radio/9`. His choices about his teams, the same for every computer, sent whole by his phone to each computer whenever one changes and again to one that was not reached, the way his other settings are (`intents.json`). `teams` is what he called each team, by its key, and the color he chose for it (`colour`, added within 9, as in `POST team/colour`); `moves` is where he put the agents opened in a project's folder (`from`, a key) — in the team whose key is `to` — with `agent` the one he moved. `at` is when he chose, in milliseconds since 1970. The tower keeps, for each key and for each `from`, the one with the latest `at` (at the same moment, the greater), so every computer comes to the same whatever order it is told in, and what two of his radios said is joined, not replaced; the newest 400 of each are kept. A team record from a newer radio whose `at` is later replaces the kept one field by field: a field it leaves out keeps what the kept one had, so a name chosen on one radio and a color on another are both kept. It gives every team of its own with that key the color he chose, and renames it (unless another team of his, here or on another computer, with another key has the name), and moves its agents whose folder has the key `from` to its team with the key `to`, making one (called what he called it, else by the key) when it has none: every such agent he did not place himself, and `agent` whatever he did with it, now and as each comes. A choice holds nothing he says in the log. A tower from before it answers not found, and the phone does not ask it again until his choices change. A team record keeps each choice as a field of its own, so more can be added the same way (how a team looks) without changing these. |
| `POST /v1/radio/team` | `{ agent, to }` → `{ callsign, team, team_key? }`, or a refusal (`to` is `{ team: { id } }` or `{ new: { name } }`) | Put an agent in another team, one that exists or a new one. A name he gave the agent goes with it; a number is replaced by the next free one there. |
| `POST /v1/radio/team/rename` | `{ team, to }` → `{ team }`, or a refusal | Rename one of his teams, by its id. `team` is the name as the tower writes it. |
| `POST /v1/radio/team/colour` | `{ team, colour }` → `Done`, or a refusal | Added within `airband.radio/9`. The color he chose for one of his teams, by its id: `colour` is a place in a radio's list of team colors (a radio with fewer counts round). The tower keeps it with the team (in `teams`, kept across restarts) and says it in the roster as `team_colour`, so every radio of his draws the team the same. A team of a project is also given it through his choices (`POST teams`), for his other computers. A tower from before it answers not found: the radio then keeps the color on the device alone. |
| `GET /v1/radio/team/org` | `?team=<name>` → `TeamOrg` | Added within `airband.radio/9`. Reads the org structure, roles, manager delegation, and allowed communication channels for a team from synced memory (`org/<team>.json`). |
| `POST /v1/radio/team/org` | `TeamOrg` → `TeamOrg`, or a refusal | Added within `airband.radio/9`. Saves (or clears when empty) a team's org structure, roles, manager delegation, and allowed communication channels in synced memory and shares it with paired computers. |
| `POST /v1/radio/agent/rename` | `{ agent, to }` → `{ callsign }`, or a refusal | New in `airband.radio/9`. Give an agent a name of its own: `to` is what follows its team's name, typed with the team's name in front or without (`Callsign::given`: letters and numbers, 32 at most; a number alone numbers it). Either way it is shown by that name alone where that tells it apart. Refused, with why, when another agent here or on another of his computers is called that. The roster carries the new name to every radio, and what he says reaches it by that name. The tower remembers it, so the agent is called it again when it comes back (a restart, a resumed session), until its tool gives its session a new title. |
| `POST /v1/radio/folders` | `{ under }` → `{ path, shown, up, folders, team, has_team }`, or a refusal | The folders inside one on this computer, by name and without the hidden ones, for choosing where a new agent works. `under` empty is his home folder, where the walk starts; `up` is the folder above, and is left out at the top of the disk. `team` is the team that works in this folder, or the name a team there would have; `has_team` says one works there already, and a new agent joins it. Any folder can be walked to, on any disk. |
| `GET /v1/radio/recent` | → `{ folders: [{ folder, shown, name, team, tools, at }], projects, projects_shown }` | The folders the coding tools on this computer have had sessions in, newest first, read from each tool's own records, then his teams no tool has a record of. `name` is the team an agent started there is in, `team` the id of the team that works there, if one does, `tools` the tools by id, `at` when the last session was. Folders that are gone, and ones in the temporary folders, are left out. `projects` is the folder new projects are made and cloned in (`~/airband` unless set with `airband projects`), whole, whether or not it is there yet: a `POST /v1/radio/project` with `make` and this folder makes it first. `projects_shown` is the same as he reads it. Both empty from an older tower. |
| `POST /v1/radio/project` | `{ name, folder, make, tool }` → `{ say, team, id }`, or a refusal | Start an agent in a folder: in a new team of this name, or as another agent of the team that already works there. The name is written as a callsign is (letters and numbers, 24 at most); `make` makes the folder first; `team` is the name as the tower writes it, `id` the team's id. |
| `POST /v1/radio/takeover` | `{ agent }` → `{ under_way: true }`, or a refusal | Have the tower take over an agent he started in a terminal: that session ends there and carries on under a held launcher of the agent's own harness, with every setting it ran with as its tool's own records say: its model, its effort and its permission mode (Codex's approval and sandbox, as the one mode of its held program that has exactly those; OpenCode's agent). `GET /v1/status` shows them as `carried_model`, `carried_effort` and `mode`, and they are kept with the agent, so a restarted tower carries it on with the same. Refused while it is in the middle of something (one that has stopped to ask him something is not: that is what taking over to answer is for), and when one of them is not known, or its launcher cannot give it: it is never carried on with one the tower picks. What can be told at once is: a refusal, with its reason, and the roster's `taking_over` says it too. Otherwise it is answered as soon as it is under way, before its terminal session is ended (given 20 seconds, then `did_not_end`) and carried on, which takes longer than a radio waits; how it ended is said only in the roster entry's `taking_over`. A radio from before reads the answer as `Done`; a tower from before answered `Done` (`{}`, read as `under_way: false`) once it was done or had failed. A desk that hears nothing of how it went within four minutes says it failed. Words sent to the agent while it is under way (an answer from a radio from before, which read the answer as done) wait at the tower, shown as waiting: once it is held they go to it as its next turn, and if it failed they go to its terminal session as they would have. |
| `POST /v1/radio/move` | `{ from: { computer, agent }, workspace? }` → `{}`, or a refusal | His phone's "Move to <computer>" in an agent's menu, sent to the computer it is to move to, naming the agent and the computer it is on as his phone introduced them. Refused at once when this computer cannot ask (messages between computers off here, or no computer linked by that name); otherwise answered at once, and the move goes on after it, for it takes longer than a phone waits. What comes of it is said in the agent's chat ("Moved here from …" here; on the computer it is on, "Didn't move to <computer>: …"). See "Moving a session". |
| `POST /v1/radio/handoff` | `{ agent, computer?, tool?, account?, settings?, note?, apart? }` → `{}`, or a refusal (`apart`, 0.9.121 on: the new session of an agent defined in memory is not that agent) | Added within `airband.radio/9`. His phone's "Hand off" in an agent's menu, sent to the computer the agent is on: its work goes to a new session of `tool` (the same when left out) as `account`, with `settings` (setting id → value, or null to pass nothing), on this computer or on `computer`, one linked to it, by the name his phone introduced it with. Only an agent this computer runs itself. Refused at once when the agent is not one of those, no launcher here starts that tool held, the computer is not linked, or it is being handed off already; otherwise answered as soon as it is taken, and what comes of it is said in the agent's chat. With `note` the agent is first asked to commit and push what it can and to write a handoff note, and the new session is told everything he said to the old one, word for word and oldest first (48 KiB at most, the first and the newest kept), then the note; where they differ his words stand. Without `note`, or when the agent writes none (its turn failed, as when its account is out of usage, or 15 minutes pass), the new session is given the conversation instead. On this computer the new session starts in the same folder, uncommitted work as it was left, takes the old one's name, and the old one is archived once the new one runs. For another computer the work is packed as a move packs it and sent with `POST /v1/peer/handoff`. An agent kept in memory (docs/design/agents.md) has its file changed to the tool, settings and computer it now runs with, and the new session is that agent with no new Allow. A tower from before it answers `404`. |
| `POST /v1/radio/giveback` | `{ agent }` → `{ cwd, argv }`, or a refusal | Give an agent the tower runs back to a terminal of his own. Its held copy is ended once it is between turns (never in the middle of one), and nothing more of his goes to it. The answer is the command that carries the same session on there, word by word, in folder `cwd`: on the model, at the effort and in the permission mode it had (the row's `in_terminal`). Refused when its row says no such command, or its permission mode is not known or not one the command can give: it is never given back in a mode the tower picks. The same happens without asking when he carries a held session on in a terminal himself: a report of its start from a process that is not the held copy (no `held` delivery, a `pid`) makes it his terminal's, what waited for the held copy goes there, and the chat says "Back in your terminal." |
| `GET /v1/radio/reads` | `{ now: { provider, offer }, failed, offers: [{ provider, offer, label, about, price, preferred, free, login, key, has_key, key_name, keys_at, asks }] }` | What can read the agents' messages on this tower, from the tower's own catalogue and in the order to show it, and which one reads now (`now` is absent when none does); `failed` is why the last reading did not work, when it did not (`Trouble`). `has_key` says only that the tower keeps a key for that provider; one key serves all a provider's offers. |
| `POST /v1/radio/reads` | `{ kind, offer, key, set }` → `{ reads }`, or a refusal | Choose what reads, by a `provider` (as `kind`) and `offer` from `GET reads`. `key` empty uses one the tower keeps. The tower tries it with a real call before keeping it. A radio cannot name a command to run. |
| `POST /v1/radio/stop` | `{ agent, queued? }` → `Done`, or a refusal | Stop the current turn of an agent the tower runs. Send now names the waiting message in `queued`. If it has already left the queue, the tower leaves the current turn alone. For an agent whose tool reads what it is given between the steps of a turn, the message, with those waiting before it, is given to it within the turn and nothing is stopped; any other agent's turn is stopped for it. A command that requires a separate turn can prevent that message from going next. Older towers ignore `queued`. |
| `POST /v1/radio/restart` | `{ agent }` → `Done`, or a refusal | Start a chat the tower runs again with its saved conversation, to pick up an update of its tool; what it was doing is interrupted. Its settings revision moves on, so a radio fetches its settings again. Offered only where its settings say `restarts`. |
| `POST /v1/radio/end` | `{ agent }` → `Done`, or a refusal | End an agent the tower runs: its input is closed, and it finishes and signs off. |
| `GET /v1/radio/settings?agent=` | → `{ agent, settings: [{ id, role, name, now?, shown?, choices: [{ id, name, widest? }], changes }] }` | New in `airband.radio/9`. The agent's own settings, as its tool's row declares them (`role`: `model`, `effort`, `access`, `plan`, `speed`), in that order. `now` is the tool's id for its value as read from the tool (a held agent's program, through its holder; one in his terminal, by its adapter), left out when not known; `shown` is what he sees. `choices` are the tool's own list where it gives one, else the row's; `widest` marks the value that lets it do the most without asking, which only the row compiled into the build says. `changes` is `{ kind: "live" }` (a held agent's tool takes it while it runs), `{ kind: "take_over" }` (one in his terminal: take it over first) or `{ kind: "cannot", why }` (`tool_cannot`, `holder_too_old`). Reads only. |
| `PUT /v1/radio/settings` | `{ agent, setting, value, confirmed? }` → the same as `GET settings`, or a refusal | New in `airband.radio/9`. Change one setting of a held agent, now, through its holder (`airband.hold/2`). Refused `bad_ask` for a setting or value it does not have, and for a `widest` value without `confirmed` (he said yes to the question naming the agent); `told` when it cannot be changed from here or its tool would not take it. Never queued: a change that cannot be made now is refused. Only this route changes a setting; the log has the setting's id and the tool's ids for the values, never his words. |
| `POST /v1/radio/archive` | `{ agent, archived }` → `Done`, or a refusal | New in `airband.radio/9`. Put an agent away, or bring it back. One the tower runs is ended first (refused while it is working); one in his terminal is only put away and runs on there. An archived agent stays on the roster with `archived` (one that has ended too, until he brings it back), sends no notifications for its reports, and is brought back by itself the moment it asks him something. |
| `POST /v1/radio/hide` | `{ agent, hidden }` → `Done`, or a refusal | Added within `airband.radio/9`; a tower that does not know it refuses it. Stop following an agent, or follow it again. Nothing about the agent changes: it is never ended, and goes on running wherever it runs. A hidden agent stays on the roster with `hidden` (one that has ended too, until he follows it again); its lines are left out of the chat, it is never read aloud or notified, his words are never guessed to be for it, what it asks him stays at its own keyboard (the tower answers its requests as no one to ask), and, unlike an archived one, a question does not bring it back. |
| `POST /v1/radio/remove` | `{ agents: [id] }` → `Done`, or a refusal when none was known | Added within `airband.radio/9`; a tower that does not know it refuses it. Forget agents he archived or hid, for good: each leaves both lists, and one still on the roster leaves it too, ended first when the tower runs it (one at work is left as it is). One in a terminal of his comes back only if its tool is heard from again. Apart from this, an archived or hidden agent that has ended and that the tower cannot bring back is let go by itself ten minutes after that was first seen. |
| `GET /v1/radio/agents` | → `{ on, memory, agents, events }` | Added within `airband.radio/9`; a tower that does not know it refuses it. The agents defined in memory, as `GET /v1/agent/engine` gives them (below), for his Agents page. Each also has `avatar?` (its picture's version: fetch it with `GET /v1/radio/agent/avatar`, show initials without), `purpose?` (its charter's one sentence about its responsibility, from its Purpose section or summarized from its charter) and, while it is `asking` on the computer that put the card to him, `card`: the id of that open line in his chat. Allow or Deny on the page is the usual `Utterance` with `re: card` and `act: {"kind":"verdict","allow":true|false}`, so it answers that same card. An agent's runs go to its own chat (`agent`); one with `reports_to` works for that agent. |
| `POST /v1/radio/agent/new` | `{ said?, change?, tool?, settings?, from? }` → `Reply` | Added within `airband.radio/9`. New agent on the Agents page: starts a chat, by the user's usual coding tool and defaults, in the memory folder (the team `agents`), with an agent told how to help the user hand off one piece of ongoing work (it asks what the agent should do, checks the relevant tools, clarifies an ambiguous brief and writes the agent's file for the user's Allow), starting from `said` if given. `tool` (a harness) and `settings` (by id) are what the user changed from their usual tool and defaults, for a new session of that tool; a tower from before them starts it on the usual. The launching effect may include `agent`, the session id to open. With `change` (an agent's name), Change on that agent's card: the chat is about changing that agent, and the changed file waits for the user's Allow as always. With `from` (a session id), Create agent in that chat's menu: Agent Builder is given the latest part of that conversation and suggests agents only from what it shows; the feed keeps "Create an agent from this chat". `say` is what to tell the user: that it started, or why not. |
| `POST /v1/radio/agent/run` | `{ name, prompt? }` → `{ ran: "started", run }` or `{ ran: "refused", why }` | Added within `airband.radio/9`. Run now on an agent's card: run on the computer that holds it, as if a trigger had fired, as `POST /v1/agent/engine/run` from the user. |
| `GET /v1/radio/agent/avatar` | `?name=` → `{ name, version, jpeg }` | Added within `airband.radio/9`. An agent's picture, its JPEG or PNG in base64; `version` is the agent's `avatar` in the list, to keep it by. Refused when it has none, or this computer does not have it yet. |
| `POST /v1/radio/agent/avatar/set` | `{ name, jpeg? }` → `Done` | Added within `airband.radio/9`. The user gave an agent a picture: a square JPEG or PNG in the historical `jpeg` field, in base64 (up to 256 pixels a side, 256 KB at most), made on the phone; none takes it away. Kept in memory beside the agent's notes, it reaches every computer; no card. |
| `GET /v1/radio/agent/file?name=` | → `{ name, path, file, notes }`, or a refusal | Added within `airband.radio/9`. One agent's file, whole (its settings and charter), and its notes: the files in memory under the folder named for it, newest first (`{ path, at, size }`, 200 at most). Refused when no agent has that name, or the engine is off. |
| `POST /v1/radio/agent/pause` | `{ name, paused }` → `Done`, or a refusal | Added within `airband.radio/9`. Pause an agent defined in memory, or let it run again: the tower sets `paused` in its file's settings and keeps that version as allowed by him from his phone, so no second card is put to him. A quiet line in his chat says so, and his other computers take the file as they take any change to memory. Refused for a version he has not allowed (allow it first). |
| `POST /v1/radio/peer` | `{ change: "switch", on }`, `{ change: "starts", on }`, `{ change: "engine", on }`, `{ change: "approves", on }`, `{ change: "your_calls", on }`, `{ change: "introduce", secret, side, name, relay? }` or `{ change: "stop", pair }` → `Done`, or a refusal | New in `airband.radio/9`. `switch` is his switch for messages between agents (on by default; turn off in Settings or with `airband peers off`), sent to every computer like his other settings. Off, `introduce` is refused `not_allowed`. `starts` was his switch for agents starting agents; agents always do now, and a tower takes it and changes nothing. `engine` (added within 9) was his switch for agent teams, which always run now: on turns on messages between his computers, as it always did, and off changes nothing (he pauses agents on their cards). `approves` (added within 9) is his switch for allowing every request for leave by itself (experimental, off until he turns it on): on, the tower answers each request that offers Allow (a tool's, a secret file transfer's, an agent's card) with Allow as it comes, with nobody asked or woken, and allows those that already wait; a question of an agent's still waits on him. A tower that does not know it refuses it and goes on asking him. `your_calls` (added within 9) is his switch for leaving every question to the agent that asked it (experimental, off until he turns it on): on, the tower answers each question an agent asks him with the words of his YOLO button, as it comes and for those that already wait; a request for leave is not a question. A tower that does not know it refuses it. The phone introduces this computer to another of his (see `airband.peer/1`): `secret` is 32 random bytes as hex that the phone made for this pair alone and gives to both, `side` (`a` or `b`) which of the two this one is, `name` the other's station and `relay` where the other pulls. The secret is kept as every secret is (`vault.rs`) and never logged or shown. `stop` ends the pair this tower calls `pair` (made from the secret, `peer::pair_of`). |
| `POST /v1/radio/clients/add` | `{ key, name, kind, device, until }` → `{ name, computer, sealed }`, or a refusal | Added within `airband.radio/9`. Make a pairing for a new client, as `airband pair` would, at the request of a client he already has (docs/pairing-from-phone.md). `key` is the new client's one-time X25519 key (base64url); `sealed` is the new pairing link sealed to it alone, labelled with this computer's name (`join::seal_to`). The same key asked again gets the same pairing. Taken only sealed with a pairing's key: the tower's own token and a radio's on this computer are refused `not_allowed`. Refused `told` when `until` has passed, after 10 clients added in a day, and at 32 pairings. Logged by the pairing's name, never its link. |
| `GET /v1/radio/clients` | → `{ clients: [{ id, name, kind?, device?, added?, added_by?, seen?, you }] }` | Added within `airband.radio/9`. Every client paired with this computer. `id` is a short tag of the pairing (`join::client_id`), never its channel; `device` is the label it gave in `POST /v1/radio/clients/me`; `seen` is when it was last heard from since the tower started; `you` is the one asking. |
| `POST /v1/radio/clients/me` | `{ device, kind, name }` → `Done` | Added within `airband.radio/9`. Which device the asking client is: a label that puts its pairings on his computers in one row, never who it is. |
| `POST /v1/radio/clients/remove` | `{ id }` → `Done`, or a refusal | Added within `airband.radio/9`. Disconnect another client from this computer, as `airband unpair` does. Taken only sealed, as adding one is; a client cannot remove itself (`told`); `gone` for an id this computer does not have. |
| `GET /v1/radio/accounts?fresh=true` | → `{ schema, accounts, note, checked_at }` | Every account of every harness whose sessions can be moved between logins. Opening usage checks the selected computer. Results are kept for five minutes. `fresh` asks to check again. Use `names_only=true` for settings and to read results as they arrive without contacting providers. A partial list has `checked_at: 0` until the check finishes. Each account's `identity` says who it is as its tool records it: `{ kind: "id", id, org }`, `{ kind: "key", fingerprint, last4 }` for an API key (SHA-256 of the key with its provider in front, made on the computer; the key never leaves it), or `{ kind: "none" }`. A radio takes two computers' accounts for one only by the same `id` and `org` or the same `fingerprint`, never by `label`. Where each tool keeps it is its row's `with.account_id`. |
| `POST /v1/radio/accounts/use` | `{ harness, id }` → the same, or a refusal | Switch the harness to that account. The tower confirms the selection locally with `checked_at: 0`. Switching does not check usage. A second switch during the first is refused, never queued. |
| `POST /v1/radio/push` | `{ provider, token }` → `Done` | Where this radio can be woken: its address at a push service (`apns` is Apple's). An empty `token` takes it away. |
| `POST /v1/radio/tools` | `{ tools }` → `Done` | The coding tools he uses, by the ids their rows give, the one he uses most first. A new agent asked for without naming a tool is started with the first; with none said and no usual launcher set, he is asked. |
| `POST /v1/radio/defaults` | `{ defaults, team?, project?, name? }` → `{ defaults, tools, folder?, usual? }` | His defaults for new agents, kept the same on every computer: `defaults` is per tool id, per catalog setting id, `{ value?, stamp: { at, by } }` (no `value`: the tool's own, nothing passed). The tower keeps the newest of each setting by its stamp (time, then device), never by which arrived last, and answers with all it holds, the tools it starts and each one's settings from its catalog row (a setting's `choices`, for a tool that lists its own, as it last listed them: the tower asks it at start and every 12 hours, with none of its agents running; `opens_with`, when the tool said, the choice it opens with when he sets none, shown as its own default), and for a team (`team`, else `project`), the folder a new agent of it works in. Applied only when airband starts an agent (New agent, a team's new agent, one started from another computer or the phone); a choice sent with that start (`settings` on `project` and `Launch`, setting id → value or `null`) wins for that agent. Each tool has `found` when it can start a chat on that computer: its program is there, or it has an account there. `account` on `Launch` (and on `project`, for its first agent), an account's `id` from the accounts list, starts the agent as that account: its tool is switched to it first when it is not the one in use (which changes it for that tool's new sessions on that computer too), and the agent is of that account's tool. |
| `GET /v1/radio/history?agent=` | → `{ revision, points: [{ id, preview }] }` | Completed conversation points, most recent first. The revision and point IDs belong to the session. The tower uses native history when available. Otherwise it offers recent conversation text it recorded for the held agent and supplies the selected prefix with the next message. |
| `POST /v1/radio/history/continue` | `{ agent, revision, point, action }` → `{ agent }` | Continue through that reply. Both actions open a new session. Rewind archives the source chat once the continuation opens. Fork leaves both chats open. An outdated selection is refused. Files in the working directory are preserved. |
| `GET /v1/radio/commands?agent=` | → `{ items: [{ name, about, hint?, kind?, source?, runs }] }` | The commands and skills the agent's tool takes in its folder, in the tool's own order, as the tool itself lists them: `kind` is `skill` or `command`, `source` is `tool`, `his`, `project` or `plugin`, each left out when nothing says. `runs` says whether one sent from here runs: `here` for an agent the tower holds, which gets his words as a turn of his own with nothing in front; `at-computer` for one reached from outside, whose tool reads his words as words. Kept until a file or folder it was read from changes. What each does is never logged. |
| `POST /v1/radio/for-phone` | `{ on }` → `Done` | Taken away: a phone from before still sends it, and it is answered and changes nothing. |
| `POST /v1/radio/resume` | `{ on? }` → `{ on }` | Whether the chats open in his terminals when this computer restarts come back after, run by airband (`airband resume`). `on` sets it; without it nothing changes. Answered with how it stands. Added within `airband.radio/9`: an older tower does not have it. |
| `POST /v1/radio/brief` | `{ text }` → `Done` | How the model that writes his summaries is to write them, in his words (at most 8000 characters), or `null` for the usual text. Only that part of the question is his: what the answer holds and its shape stay the tower's. Never logged. |

### The feed

A `Feed` is `{ schema, rev, messages, roster, roster_rev, seq, open, quick, station, model, direct, reads, reads_failed, reading?, answers, log? }`.

- `schema`: the version the feed is written in, which is the one the radio asked in (`airband.radio/8` or `/9`).
- `model`: the identifier of the computer's model as its system gives it, for the radio to show its shape by;
  left out when the system gives none.

- `open`: the id of every message that needs him and is unanswered, whether or not it is in `messages`.
- `quick`: the quick messages to offer, each `{ label, text }`: six standard ones, then his own
  (`airband quick add`). Sending one is an utterance with that `text` and `label`; the chat shows the label.
- `station`: what this computer is called.
- `direct`: addresses where a paired radio may reach this tower without the relay, `http://<address>:<port>`:
  its local network addresses when `airband lan` is on, and its Tailscale addresses (see The sealed route).
- `reads`: what reads the agents' messages on this tower, in words, only to show; `reads_failed`: why the last
  reading did not work, when it did not, as a typed `Trouble`.
- `reading`: new in `airband.radio/9`: what reads, by its ids, `{ "kind": "offer", "provider", "offer" }` or
  `{ "kind": "nothing" }`. A radio tells that it changed by this and `reads_failed`, never by `reads`. Left out
  for a radio of 8; a radio that is not told it does not know it.
- `answers`: what came of things this radio said (see "What he says").
- `log`: new in `airband.radio/9`, and optional: the id of the chat this tower keeps, made once with the file it
  keeps it in. A radio that sees it change holds lines of another chat (the file was made again, or replaced)
  and starts again from nothing, as when `rev` goes back. Left out for a radio of 8, and by a tower from before
  it; 147 passes over it.
- `engine_on`: added within `airband.radio/9`: agent teams (the engine that runs the agents defined in memory)
  run at this computer. Always sent now (they always run), for a phone that still reads it; left out for a radio
  of 8, and by a tower from before they always ran while they were off there.

A message is `{ seq, id, at, from, badge, his, group, team, to, to_agents, kind, text, long, options, recommended,
multiple, read, own_session, queued, seen, cancelled, held_there, permission, pictures, files, agent, rev, links, open, not_read, note, news, peer?, ended? }`.

- `agent` is the id of the agent that said it, the same as `id` in the roster; `from` is only what it is called
  now. A message with `his` set is something he said: through a radio, or typed to an agent at its own keyboard
  (with any pictures he pasted), which the tower adds with the time he typed it. So a radio orders messages by
  `at`.
- `kind` is `needs-you`, `report`, `fyi`, `stalled` or `unjudged` (`radio::Kind`, a closed list: a new kind is a
  new version of this protocol, never sent to a radio of a version that lacks it). `stalled` means the agent said what it would do next and stopped, with nothing asked. `unjudged` means
  no model read it: it is shown as the agent wrote it, marked so.
- `text` is one sentence, or up to about 90 words when the message answers something he asked to have
  investigated or leaves him several things to do. The news comes first and a question last, and what was
  shipped keeps its number. A note on the way from an agent long at work is an `fyi` message. Keys and tokens
  are masked. `long`: `message/<id>` has more.
- `options` are answers he can tap, up to three from the judge or four from a harness's own question.
  `recommended` is the position of the one the agent itself recommended, never a default. `multiple`, added
  within `airband.radio/9`, says he may pick several of them (a harness's question that takes several, while it
  still waits on him): a client lets him mark any of them and sends all he marked in one utterance, `re` this
  message and `picks` their positions. Left out for a radio of 8, which offers them one at a time.
- `read`: two or three words for something in the message he should be able to read whole ("the refund
  email"). A client offers the full message under that name.
- `own_session`: the agent said it takes this answer only from him in its own session, and not from a message
  passed on to it. The reading model decides this from the message. For an agent the tower does not run, what
  a radio sends is such a message, so a client says so and offers to take the agent over; after that his words
  reach it as his own. No `options` come with it.
- `queued`, `cancelled` and `held_there` are one state (`Delivery`): at most one is set.
  `queued`: he said it to an agent the tower runs, which is busy; it waits until the agent stops. `seen` is
  when the agent took it in. `cancelled`: he took it back, or the tool of every agent it went to turned it away.
  `held_there`: the agent's tool holds it at his computer until he lets it in there.
- `links`: the web addresses that go with the message, each `{ address, host, kind, name, symbol, title }`: the
  ones in the agent's words, and what its tool said it made. `kind`, `name` ("Pull request") and `title` are
  there only when the tool that made the thing said so in its own records (a `made` event); what each kind is
  called is one file in `catalog/links/`. Nothing is read from how an address is spelled, so an address no tool
  said anything about has only its `host`, and a client shows it as a plain link.
- `pictures`: up to four of `{ id, width, height, bytes }`. A copy is a JPEG, 1600 pixels at most on its long
  side. Nothing is sent until a client asks for it. A picture that is the first frame of a video he attached
  also has `video: { id, bytes }`, the video itself (new in `airband.radio/9`).
- `files`: the files with no picture (a PDF, a zip) that went with it, each `{ name, bytes, id? }` by the name the
  tower keeps it under, made safe: for something he said, the ones he attached (the name the agent is given); for
  an agent's message, the ones it sent him (`POST /v1/agent/share`), which carry `id` for `GET file/{id}`. A
  client shows each as a chip, and opens one with an `id` once fetched. Added within `airband.radio/9`; never
  sent to a radio of 8.
- `open`: it needs him and nothing has answered it. A question stays open until he says something to the agent
  that asked, he dismisses it, the agent asks a newer one or speaks past it three times, or six hours pass. A
  permission request is open while its harness waits, and never once it is over.
- `ended`, added within `airband.radio/9` and left out by a tower from before it, is on the line of a request for
  leave that is over: `{ how, asked, on?, harness? }`. `how` is how it ended (`radio::RequestEnded`): `allowed` or
  `refused` by him from a radio, `settled-there` (answered at the tool's own keyboard), `refused-by-tool`,
  `at-keyboard` (the harness stopped waiting for the phone and asks there), `ran-out` (the time its tool gave it,
  its hook's wait), `tool-lost`, `replaced` (the agent asked something newer), `gone` (the agent moved on: nothing
  asked after it), `agent-gone` (the agent ended) or `tower-restarted`. A value a client does not know is read as
  over all the same. `asked` is what it asked, without the question at its end ("Wants to open the site."). `on` is
  the kind of client he answered on (`phone`, `mac`, `pc`), when it said; `harness` the asking agent's tool by its
  id. A client draws the line folded, as `asked` and how it ended in its own words, with no answers; `text` says
  the same in the tower's words for a client that does not read `ended`. Never sent to a radio of 8.
- `call`, added within `airband.radio/9` and left out by a tower from before it, is on the line of a request for
  leave to call a tool whose row has no words for it, waiting or over: `{ server?, tool, input }`, the tool by its
  typed id (`server` for a server's tool, "airband" for airband's own) and what it was given, each text in it cut
  to 4,000 characters. A client draws the call itself, never `input` as JSON text: airband's own tools each their
  own way (a message to another agent as a line between agents), any other as its server and tool and its
  arguments as short rows (`airband_core::tool_call`). `text` says it in the tower's words for a client that does
  not read `call`. Never sent to a radio of 8.
- `account`, added within `airband.radio/9` and left out by a tower from before it, is on the line telling him an
  agent's turn failed for a reason that is its account's, which switching to another account fixes: `usage-limit`,
  `sign-in` or `billing` (`airband_core::failure::AccountProblem`; a value a client does not know is an account's
  problem all the same). `text` says what went wrong. A client puts the accounts of the computer the line came
  from a tap away. Never sent to a radio of 8.

A roster entry is `{ id, callsign, team, harness, waiting, state, subagents, doing, held, terminal, ends, model,
effort, reach, commands?, tasks?, stops?, taking_over?, gives_back?, settings?, archived?, hidden?, renames?, takes_over?, team_key?, folder_key?, team_colour?, numbered_at?, active_at?, reports_to? }`. `model` is the model it runs on as a person would say it ("Opus
4.7") and `effort` how hard it is set to think, each when its harness can tell. `reach` is `{ "kind": "reaches" }`, or `{ "kind": "no_way_in", "take_over": bool }` for an agent
the tower has nowhere to send messages to, with whether this computer can take it over (`POST takeover`). `state` is `working`, `asking`, `stalled` or `idle`. `working` means something is happening: a turn the tower runs is going, a tool call has no result yet, or the agent or a helper of its own was heard doing something (an event that shows work, its record written) in the last 15 minutes. A turn its tool never said was over, or helpers that are only there, show `idle` past that. `doing` is what a working agent is doing right
now, asked of its adapter every two seconds while a radio is reading the feed. `held` marks an agent the tower
runs; `terminal` one he started in a terminal; `ends` one the tower can end. `unstarted` (added within 9) marks one the tower runs and has not started since the tower itself started: its process ended with the computer, the tower starts none by itself, and it starts when it is next spoken to or on `POST restart`; `was_working` with it says it was in the middle of a turn then, which is over. `commands` counts the times its tool has listed its commands anew (left out while it is 0): a radio holding its list (`GET commands`) asks again when it changes. `tasks` is its task list in order (`{ id, title, status }`), left out when it keeps none; a radio that does not know it leaves it. `stops`, new in `airband.radio/9`, says whether he can stop what it is doing from a radio (`POST stop`), by the one rule `POST stop` keeps to (`rules::stops`): the tower runs it, the way it was started can stop it, and it is working. Left out for a radio of 8; a radio whose tower does not say it offers no Stop. `gives_back`, new in 9 too, says whether he can give an agent the tower runs back to a terminal of his own (`POST giveback`): the tower runs it, and its tool's row says how it is carried on in a terminal on the model, effort and permission mode it has. Left out for a radio of 8 and by a tower from before it; a radio whose tower does not say it offers no such action. `taking_over`, new in `airband.radio/9`, is a take-over he asked for (`POST takeover`): `{ kind: "taking" }` while it is under way, or `{ kind: "failed", why }` with the reason typed (`not_running`, `already_held`, `no_launcher`, `several_launchers`, `no_folder`, `no_process`, `busy`, `no_team`, `not_in_mode`, `did_not_end`, `not_carried_on`, `stopped`) until the next is asked; left out once it is done (the agent is then `held`, and the chat has its line saying it is on airband now). `settings`, new in `airband.radio/9`, counts the changes to its settings made from a radio (left out while it is 0): a radio holding them (`GET settings`) asks again when it moves. `archived`, new in `airband.radio/9`, says he put it away (`POST archive`). `renames`, new in 9 too, says he can give it a name of its own (`POST agent/rename`); a radio whose tower does not say it offers no Rename. `takes_over`, new in 9 too, says one it reaches but does not run (he started it in a terminal) can still be taken over; one with no way in says the same in its `reach`. `team_key` and `folder_key`, new in 9 too and left out by a tower from before them, are the team key of its team and of the folder it was opened in. `team_colour`, added within 9, is the color he chose for its team (`POST team/colour`, or his choices), a place in a radio's list of team colors: a radio draws the team in it over a color of its own choosing. Left out while he chose none, for a radio of 8, and by a tower from before it; a radio then colors the team as it chooses, as before. `numbered_at`, added within 9, is when the agent was given the number it goes by, in milliseconds since 1970 by its computer's clock: given once, when it first appeared (or moved to another team), and kept with it, across restarts too. A new agent takes the lowest number in use by nobody, here or on his other computers; a number is free again only once its agent has ended or he put it away (one brought back that finds it taken takes the next free one). Left out for an agent with a name of its own, for a radio of 8, and by a tower from before it. A radio tells it to his other computers in `POST taken`. `active_at`, added within 9, gives the minute the tower last saw the session or one of its helpers working, in milliseconds since 1970. Older towers omit it. `reports_to`, added within 9, is the name of the agent in his memory it reports to (`reports_to` in its file, docs/design/agents.md): what it would tell him goes to that one, and its lines come quietly (no notification, not read out on a call), except a request for leave and its answers to what he wrote it. A radio may show it under that agent. Left out for one that reports to nobody, for a radio of 8, and by a tower from before it. `defined_as`, added within 9, is the name in his memory of the agent this session runs (its file's `name`): what another agent's `reports_to` names, whatever the session is called, so a radio puts a worker under the session that runs its lead. Left out for a session that runs no agent defined in memory, for a radio of 8, and by a tower from before it.

A team key says which project a team is, the same on every computer of his, worked out by each computer alone from its own disk (`routing::TeamKey`): `{ "remote": "github.com/him/shop" }`, the project's git remote (`origin`, else the first listed) with no scheme, user, password, port or `.git`, in lower case; else `{ "folder": "work/shop" }`, the folder's place under his home (its whole path when not under it), its folders' names in lower case with `/` between; else, for a team with no folder that he or a model named, `{ "named": "ideas" }`. A folder whose project already has a team here joins it, so every clone and worktree of one project is one team; a radio puts the agents of every computer whose teams have the same key in one room, called what the first of his computers calls it. A remote on the computer's own disk (a path, `file://`) is no key another computer shares, so such a project is keyed by its folder.

### The reading queue

There is no separate list of what is unheard. Each line an agent says carries where it stands with being read
out (`aloud` in the `messages` table): `waiting`, `handed` to a radio, `heard` on a radio, `seen` on a radio's
screen (`POST seen`), or `dropped` with a
reason: `routine` (the judge found nothing for his ears), `superseded` (its agent said something newer),
`answered` (it was waiting on him and he spoke to the agent, or it went back to work), `dismissed`,
`agent_gone`, `stale` (said long before he turned reading aloud on), `permission_ended`. One function changes
it (`Inner::set_aloud`, `tower/aloud.rs`), and every change is a line in the tower's log:
`aloud: shop two (9a41…) waiting → dropped (superseded)`. `airband status` and `GET /v1/status` list what is
unheard and the last twenty changes. A report whose agent has gone is still read out; a question it was
waiting on is not.

### What he says

An `Utterance` carries an `id` that is the same on every retry, and one without is refused. The tower writes
a receipt for it and answers at once, `{ "state": "taken" }`: it has it. No request waits while a model works
out who the words are for. What came of it is told three ways, all the same `Outcome`:

- in the feed of the radio that said it: `answers: [{ id, state: "answered", reply }]`, which also ends a
  waiting `GET feed`;
- to the same utterance sent again: `{ state: "taken" }` while it is being answered, then
  `{ state: "answered", reply }` for good, from the receipt, across restarts;
- for something the relay kept and the tower would not take when it came back: `{ id, state: "rejected", why }`
  in the feed (`why`: `too_old`, left more than a week before).

A radio keeps what he typed in its outbox until it has the outcome. It sends the next only then, so his words
reach his agents in the order he said them. If no outcome comes by the feed it asks again every quarter of a
minute. A receipt with no answer that this tower is not answering was left by a tower that stopped part way:
the words are taken up again, unless the record of deliveries shows they already reached their agents.

A message of an agent's that was to be read out while he had reading aloud on, and was not, says so in the feed
(`not_read`: `superseded`, `answered`, `dismissed`, `agent_gone`, `permission_ended`). A radio marks the line
and shows the reason when he asks.

`news` is set while a message of an agent's deserves a notification and is still to be heard. It goes false the
moment the message stops being news (heard, seen, a newer line, his answer, the request over), and the message is sent
again then (its `rev` moves on), so a radio's own copy of what is news (the phone's dashboard tile) follows it.

`peer`, added within `airband.radio/9`, is on a quiet line that is a message between agents on two of his
computers (`airband.peer/1`): `{ thread, agent?, own_answer?, wrote?, writer?, reader? }`. `thread` is the conversation (A2A's `contextId`),
which `GET thread/{id}` has whole; `agent` the agent on this computer that asked or was asked; `own_answer` says it
is that agent's answer, which its chat already has as its own line; `wrote` that it is the one that asked, where
otherwise it is the one asked. With either, `agent` is who wrote the line, and what he answers to the line on his
phone goes to that agent, on the computer that has it. `writer` and `reader` are the agent that wrote it and the
one it was written to, each `{ computer, agent, id?, here? }`: the computer as this one calls it, the agent's name
there, its id there when this computer knows it, and `here` when it is on this computer. A radio draws the line's
header from them; the line's `from` is the same in words, for what is said of it rather than drawn. The same message is a line on both computers
under one id: the phone shows it once, in the chat of the agent on each that asked or was asked, and opens the
conversation from it. Kept only while the tower runs, as the conversations are.

Nothing is decided by matching his words.

- A leading tag names who it is for: `@shop2`, `@shop` for the group, `@all`. Spoken names are not read by
  rule; the model reads them.
- With `re`, it goes to the agent that said that message.
- Otherwise a model reads his words against the last thing each agent said, among the agents in `scope` or all
  of them, and against the projects, tools, models and efforts a new agent could be started with. It picks an
  agent, or says he wants a new one: "with fable high, find out why checkout is slow". Only a project the tower
  knows and names a launcher lists are taken from its answer. When it is not sure, the tower asks "Who is that
  for?" and gives the candidates in `ask`.
- With `began_after`, the model is shown that agent first, marked as the last to write to him before he began,
  and told to read his words as for it unless they name another agent or are plainly about something else; it
  says which in its typed answer. When it is not sure and nothing points away from that agent, his words go to
  it rather than asking him. Read as for several agents, he is still asked (`ask_all`).
- The model is also shown the last lines in front of him (`recent`, or this computer's own when the radio sends
  none), oldest first, each under who said it; words that point back at one of them ("why does 142 still…") are
  for the agent that said it. The agent of `began_after` on another computer is always listed among that
  computer's agents, first.
- When no model answers: with one agent running and no way to start another it is for that one; otherwise he
  is asked, with the agent of `began_after` offered first.

What a button does is never sent as words. An utterance carries it in `act`, as what it is:

- `{"kind":"verdict","allow":true|false,"always"?:true}`: yes or no to the request for leave that `re` names. `always` (added
  within `airband.radio/9`) with a yes allows it from now on, on a request whose message offers that (`always`: the
  words that finish "Always allow …"; show it as a third button, Always allow); a tower from before it, or a request
  that does not offer it, takes it as allowing this once. Only this allows
  or refuses outright; words of his own in reply to a request are read by a model, and only a plain yes allows.
- `{"kind":"control","control":"poke"|"more"|"repeat"|"status"|"skip"|"hold"|"resume"}`: a control the tower
  answers itself. A poke sends "Keep going." to every stalled agent, within `scope` if one is given.
- `{"kind":"launch","team":…,"tool":…,"model":…,"effort":…,"task":…}`: start a new agent. Each is an id from
  a list the tower gave.
- `{"kind":"option","index":n}`: he tapped the nth answer the message `re` offered; `text` is its words.

`to` lists the agents he picked on his screen, by id. `text` is then only ever what he said or what the chat
shows for a button: "/poke", "Allow" or "launch shop" typed or said are words for an agent, like any others.

A callsign is the project's folder name plus a number in order of arrival ("shop one"), unless he named the
session himself: then it is the project plus that name ("shop 2" → shop two, "removals" → warehouse removals).
As typed parts a callsign is `{ project, number, named, with_team? }`: `number` is what follows the project's name,
`named` says it is a name and not a number the tower handed out, and `with_team` (new within `airband.radio/9`,
left out while false and for a radio of 8) said he gave the name with the team's name in front ("ff pc" in team
ff), to be shown whole. From 0.9.124 nothing sets it or reads it: a name is shown by `number` alone wherever that
tells the agent apart, however it was typed, and the team is shown beside it.
For Claude Code the name is the one given to `/rename` or to `/remote-control <name>`. A session that holds a
number someone's name asks for moves to the next free one.

An account is `{ id, harness, label, identity, live, limits, problem }` (`identity`: see `GET accounts`). `label` is what to show (for Claude Code, the
email); `live` marks the one in use. Each of `limits` is `{ name, used, resets_at }`: the window ("week",
"5 hours"), from 0 to 1, and milliseconds since 1970. `problem` says why the account could not be checked.
Nothing that could sign in as an account is ever sent.

### Listening and speaking

Neither is part of this protocol. What listens and what speaks are chosen on the radio and run by it: a model
on the phone, or a service the phone reaches itself with a key of his kept on it. The tower is sent words and
sends words. It has no voice, hears no recording, hands out no pass and holds no key for either.

## `airband.relay/1`: sealed requests

The tower is behind a home router and cannot be called from outside, so both ends call out to a relay:

    phone  ──POST call──▶  relay  ◀──GET pull───  tower      the phone's request, sealed
    phone  ◀──response───  relay  ◀──POST reply──  tower      the tower's answer, sealed

Pairing gives the phone and the tower one 32-byte secret; the relay never has it. From it both derive, with
HKDF-SHA256, the channel's name, the pull token that lets only the tower pull from the channel, the radio token
that lets only the radio send to it (`Keys::radio_token`), and one ChaCha20-Poly1305 key per direction (RFC
8439, a random 96-bit nonce on each message). The relay stores the hash of each token.

Inside each sealed request is `{ t, id, method, path, body, schema, presence }`: an `airband.radio/9` call with
the time, a random id, and where the radio stands as it makes it (`presence`: on a call or not, showing the chat
or not). The tower answers 409 to one more than two minutes off its clock, drops one it has answered
before, answers 426 (`other_version`) to a `schema` it does not speak, and serves only `/v1/radio/`. The sealed
request's `schema` stays a plain string, so one in a version the tower does not read is still opened and
answered as such. The answer is
`{ id, status, body }`, and the phone refuses one that is not to its own request.

`airband.relay/1` is part of how the keys are derived, so a later version cannot read or be read by this one.

### The sealed route

`POST /v1/sealed/<channel>` on the tower takes the same sealed request and answers with the sealed answer:
404 for a channel it does not serve, 400 for a request the pairing's key does not open or that it has answered
before. The tower serves it on every address it listens on. On its Tailscale addresses (100.64.0.0/10) and
its local network addresses (private IPv4 ranges, when `airband lan` is on) it serves nothing else: any other
request there, one with a token included, is refused `not_allowed` (403).

A radio paired through a relay tries the addresses in the feed's `direct` first and uses the relay when none
answers. Something he said goes straight too, with the relay behind it: a quarter of a second behind while it
is not known whether the tower is at those addresses, and only when the straight try fails or takes two seconds
once one has answered. The tower takes his words once by their id, whichever way they come. Only while the relay
still holds earlier words of his does what he says next go by the relay first, so it keeps its place behind
them.

### The relay's routes

Every request on a channel carries a token, `Authorization: Bearer <token>`, and the relay compares its SHA-256
with the hash it holds, in constant time.

| Who | Routes | Token |
|---|---|---|
| The tower | `PUT /v1/channels/<channel>` (open), `GET …/pull` (held 25 s; `x-airband-pull`, `x-airband-got`, `x-airband-tower`, `x-airband-answering`), `POST …/reply/<id>`, `POST …/push`, `DELETE` (close; `airband unpair` sends it) | The pull token. Opening a channel the relay does not know also takes the relay's admission key (`x-airband-admission`), if it has one. 403 with another channel's token: whose a channel is is what the relay's records say, so two towers opening one name at once are told the same. A closed channel is remembered as closed: opening it again is 410, and only a new pairing (a new channel) opens one. |
| The radio | `POST …/call`, `POST …/queue` | The radio token. 401 without it, with a wrong one, or on a channel that does not exist: the same answer for all three. On a channel its tower closed, the radio's own token is answered 410 `ended`, for good: the relay keeps the hash of that radio's token with the closed channel. Any other token there is 401, as above. |

The tower gives the relay the radio token's hash in `x-airband-radio-hash` when it opens the channel; a channel
is not opened without it, and nobody changes it afterwards.

The relay has no speech service and lends none: what speaks and what listens is a model on the phone or a
service the phone reaches with a key of his own.

Limits, each answered with 429. Per channel in a minute: 4500 calls and 90 messages left in `queue`;
from one internet address, twice that across all channels. At most 24 calls wait for an answer on a
channel at once. Requests and queued messages are at most 256 KiB. A pull may advertise
`x-airband-reply-limit` in bytes for its reply, up to 1 MiB. Without it the tower uses 256 KiB.
A relay feed page fits the reply by sending fewer lines. Direct connections keep the usual line limit.
New channels: 10 a day from one internet address and 300 an
hour in all; one refused by either is counted by neither, and an opening that opened nothing is not counted.

### Meetings

Where a new client and one he already has meet while he adds it (`airband.join/1`, docs/pairing-from-phone.md).
Not a channel: no token opens one, and nothing in one admits anything. `m` is 32 hex characters made from the
one-time key the code carries (`join::meeting_of`).

| Route | Who | Meaning |
|---|---|---|
| `PUT /v1/meetings/{m}` | the side that shows the code | Open it until `x-airband-until` (seconds since 1970; 10 minutes at most). 409 when it is open already; 429 past 20 in an hour from one internet address. |
| `POST /v1/meetings/{m}` | either side | Leave one message (16 KB at most, 8 in a meeting; 60 a minute from one address). 404 when no meeting is open there. |
| `GET /v1/meetings/{m}?after=<n>` | either side | `{ said }`: the messages after the `n`th, as they were left, held open up to 25 s. 404 when none is open. |

A meeting is held in memory and forgotten when its time is up or the relay restarts. What is said there is
sealed by the two sides (`join::Message`); the relay sees sizes and times.

### Notifications

A radio that has given the tower an address (`POST push`) is woken for a message judged `needs-you` or
`report`, one no model read (`unjudged`), a permission card, or a question a harness puts to him, while the message
is news (still to be heard); and for a "Who is that for?" about words he said from it (see below). Once per message, and not on a radio that is
on a call or showing the chat: such a radio asks for what follows a message within a moment of getting it, and
one that follows without showing it says so (`showing_chat: false` in its `Presence`).

What is sealed is a `Pushed` (`feed.rs`): `{ "act": "show", "notice": Notice }` or `{ "act": "count", asking }`. An
older tower also sent `{ "act": "withdraw", id, why, asking? }` when a line stopped being news; a phone takes its
count and leaves the notification it names where it is.
The `Notice` is `{ id, from, agent, badge, group, team, station, text, kind, options, permission, cut, holding,
rev, until, replacing, state, who_for, asking? }`. `state` (new in `airband.radio/9`) is what its agent is doing as it is sent, as the roster says it. `replacing` marks a notice that takes the place of the one shown under the same tag
(the line as a model read it, after the phone was first woken with it as written): quietly, with no sound, no
banner and the screen left dark, and not at all once he has put that one away. `text` is the line exactly as the chat shows it (cut only to fit), and `rev` the line's change
count, which the app follows the chat to before it shows the message (`Desk::open_message`). `holding` says an
agent waits on his answer (a request for leave, or a question through its tool): the phone shows it as Time
Sensitive. `until` is the tool's own time for the request, if it gave one. Once shown, a notification stays in his
history: when its line stops being news (heard, read on another of his devices, superseded, answered, the request
over, and the rest) nothing is sent to any phone. An Allow or an answer given on one whose request is over does
nothing, and he is told so (`request_over`, `stale_answer`). A notification and newer words for it are kept under
the line's tag (`Keys::notice_tag`, HKDF of the line's id with a key from the pairing secret), so neither the relay
nor Apple learns the line's id.

`asking` (added within `airband.radio/9`, on each) is how many of this computer's agents wait on him as it is
sent: those whose roster `state` is `asking` (a question, a request for leave, or blocked on his reply), none he
put away. It is the phone's icon badge, which counts agents waiting on him, not unread lines. Each tower knows only
its own agents, so the phone keeps the last count of each computer (`asking.json` in the folder the app shares
with its notification extension, by the computer's id, which is the pairing's relay channel): the extension
sets that computer's count from each notification it opens and sets the badge to the sum; the app, whenever it
runs, sets the count of every computer it has heard from since it started and the badge to the sum
(`DeskView::waiting_on_you`, `DeskView::badge`). When fewer of a tower's agents wait on him, the tower sends each
phone that may show more a `count` with the new count, once the drop has lasted three seconds, `quiet` and under
no tag: Apple hands it to the app in the background (`application(_:didReceiveRemoteNotification:)`), which sets
the badge, and nothing is shown, so no stand-in words can appear for it. iOS holds such pushes back as it likes, so
the badge may come down late; it is right again with the next notification or when the app opens. Not to a radio
showing the chat: its app sets its own badge. The count is sealed: the relay and Apple see no badge. The tower
seals each with a third key from the pairing secret (direction `push`) and asks the relay to pass it on:

| Call | Body → answer | Meaning |
|---|---|---|
| `POST /v1/channels/<channel>/push` | `{ provider, to, sealed, question, replaces, quiet, passive, until }` → `{ sent, why }` | `to` is the phone's address, `sealed` the notification in base64 (2400 bytes at most before base64), `question` whether it is one. `replaces` is the line's tag (letters and digits, 64 at most) the push service keeps only the newest notification under (Apple's `apns-collapse-id`); `quiet` asks for nothing to be shown: Apple is handed it for the app in the background (`apns-push-type: background`, priority 5, `content-available` alone, no tag), a count; `passive` asks for it to be shown with no sound and no lit screen (newer words in place of one shown); `until` (seconds since 1970) is when it stops being worth delivering. 200 sent; 400 not a request, or one of the wrong shape; 410 the address is no longer good and the tower forgets it; 429 more than 60 from this channel in ten minutes, or 240 from one internet address; 503 this relay has no such push service; 502 the service refused or could not be reached. `why` says which, as a fact (`NotPushed`: `refused` carries the service's status); the push service's own words stay in the relay's log. 403 and 404 (not this channel's tower, no such channel) carry no answer of this kind. |

The relay holds the push service's key and adds the same visible words to every notification it shows ("airband",
"New message" or "An agent needs you", by `question`), which is what shows if the phone cannot open it; a quiet one
carries no words at all. The relay and the push
service learn only that a notification was sent, when, to which phone, whether it was a question, and which earlier one (by an id that means nothing else) it takes the place of. The phone
opens it with `open_notice` in the radio core. An answer given on the notification is an ordinary
`POST utterance` with `re` set to the notification's `id`.

When the tower cannot tell which agent his words are for, it holds them and asks him back (`ask`, `question`
in its reply). Working that out can take a model a while, and he may have put the app away meanwhile: then the
radio that said them is woken with the question, once. Not while he has the answer in front of him: the tower
waits for the answer to be in that radio's feed, and a radio showing the chat that asks for what follows it, as
for a line, has it; one on a call has it read out. The `Notice` then carries `who_for` (added within
`airband.radio/9`; a phone that does not read it shows `text`, which asks the same in words):

```json
{ "held": "q-7c1e…", "words": "move the order to friday", "cut": false,
  "candidates": [{ "agent": "8f2c…", "name": "shop 2", "badge": "S2", "computer": "studio" }] }
```

`held` is the id the words are held under (the reply's `question`), and the notice's `id` too, so what takes the
notification down goes under its tag. `words` are his, cut to fit when long (`cut`); what goes to the agent is
the whole of what the tower holds. `candidates` are the agents they could be for, in the order the tower ranks
them, each by id, by its name as a screen shows it, its badge and the computer that has it. All of it is in the
sealed notice; the relay and Apple see only what they see of any notification, and no question id: `replaces`
is its tag.

His answer from the notification is the one the app sends when he picks a candidate: `POST utterance` with a new
`id`, `answers` set to `held`, `to` the one agent he picked, and no `text`. It is answered like any utterance
(`{ state: "taken" }`, then the `Reply` in the feed and to the same id asked again). The first answer to a
question sends the words held to the agent picked (`effect` `sent`, `settles` the question), once. Any later
answer, from the app or a notification, sends nothing and says why in `stale_answer`. When the question is settled,
the notification stays where it is.

### When the tower is away

A relay answers a call with 503 when its tower is not there: no pull of its is held open, and none was just
answered that the tower is coming back from (or a call waited its whole 40 seconds and no pull came). What he said is then left with
the relay: `POST …/queue`, the same sealed request, with the utterance's own id in `x-airband-id`. The relay
keeps at most 200 per channel for a week, and one left twice under the same id is kept once; one left again
after its week is kept again, as new. When the tower pulls again it is handed them oldest first, one at a time,
each marked `x-airband-kept`; its reply, with the same header, takes that one off the relay. A tower pulls
one at a time. Each pull says the version it speaks (`x-airband-pull: 3`, the only one the relay takes) and names
the request its previous pull got and read whole (`x-airband-got`, said again until a pull is taken: 200 or
204). It also names the tower, a random id made once on each computer and kept there, a new one made when
its files are copied to another machine (`x-airband-tower`), and the kept request it is still answering for (`x-airband-answering`). A request handed over that the next pull does not
name never reached the tower (its connection gone on the way, or the body cut off): it goes back to the front of
the line while its radio still waits, and a kept one is handed over again. A kept one the tower got and a later
pull no longer names as being answered is handed over again too: its answer did not reach the relay, and the
relay still keeps it. Nothing else kept is handed over meanwhile. An older pull still held open when a newer one
comes is answered 204 and takes nothing. The tower opens its channel again after it starts or loses its
connection, saying the same headers as a pull: a request handed before and not named as got is handed again,
and a kept one goes as on a pull (kept in its hands while the opening names it as being answered, handed again
when it does not). A pull, or an opening, the relay
does not take is answered with a `PullRefused` that says why: 426 `{"refused":"other_version","older":"tower"|"relay"}` (the pull speaks only version 3)
names the side to update. While another tower's pull is held open (its own id in `x-airband-tower`), the first
time is 409 `{"refused":"ask_again"}`: that pull is let go, and this tower asks again a second later, telling him
nothing. A tower still there pulls again first, and then it is 409 `{"refused":"another_tower"}` (its settings
copied to another computer), which takes nothing and lets go of nothing; a tower that is gone (one that
restarted under a new id, its connection kept by a proxy) does not, and the asking again is taken. The tower takes a kept request only if it is an utterance with an id,
and tells the radio in its feed when it will not take one (`rejected`). The radio shows a kept message as with
the relay until the tower's outcome for it arrives.
While some are still kept, the relay turns back a new utterance (409 to a call that carries
`x-airband-ordered`) and the radio leaves that one with the relay too, so everything arrives in order. Each of
these refusals of a radio's request carries a `CallRefused` (`airband_core::relay`), which the relay writes and
the radio reads, with its status agreed in that one type: 409 `{"refused":"behind"}` (earlier messages still on
their way), 503 `away` (the tower is not connected), 504 `tower_silent` (the tower took it and did not answer in
time) and 410 `ended` (the pairing was ended). A refusal about the request itself (its token 401, its size 413,
too many 429), and 507 to a `queue` when 200 already wait for that tower, carries none. Files
he attaches wait on the phone.

### What is written down, and where it stays

Nothing is uploaded: no log, no trail and no diagnostic leaves the device it was made on.

- **The phone** keeps, in a file of the app's own beside the saved chat (`trail.json`), the last 300 requests that failed and
  every try at sending something he said: the time, the kind of request (`POST /v1/radio/utterance`, with nothing after a `?`), the way it went
  (relay, own network, kept at the relay, or straight to a computer paired with no relay), how it ended and how long it took. Each failure is one named cause
  (`LinkError` in `crates/airband-radio/src/link/errors.rs`): no connection, timed out, the relay says the computer is not connected
  (503), earlier messages still on their way (409), the computer took it and has not answered (504), another
  relay status, the relay would not keep it, an answer that cannot be read, or the computer's own refusal with
  its explanation. What the tower is told in passing (he heard this, he saw that) and did not get is counted. A message that has not gone shows how its last try
  went, each way, under its bubble; one that cannot go, or that half an hour did not send, stays in the chat
  with the reason and Send again. Settings, Connection shows how each computer was last reached and copies
  the record to the clipboard. Nothing he or an agent said is in it.
- **The tower** writes to `~/.airband/airband.log` on his computer: a line for everything he says (its id,
  how it came, what became of it, how long it took), a line for each request it refuses and each answer that
  does not reach the relay, and every change to the reading queue.
- **The relay** writes one line for a radio's request that fails, from what it handled itself: the route
  (`call` or `queue`), the status, the time taken, the size of what was sent, how many requests were in flight
  on the channel, whether messages are kept for its tower and whether the tower has been pulling, and the
  first six characters of the channel's name. It cannot write what was sent, because that is sealed and it has
  no key. It writes no token and no internet address.

### What it does not give

Forward secrecy. Recorded traffic plus a later-stolen pairing secret can be read; `airband unpair` and pairing
again makes a new secret. Details and tests: `crates/airband-core/src/relay.rs`.

The pairing link (`crates/airband-core/src/pairing.rs`) is `airband://pair?schema=airband.pair%2F1&relay=…&secret=…`;
with no relay, `…&secret=…&at=…` (sealed the same way, straight to the tower at the addresses given); and for a
tower on the same machine, `…&url=…&token=…` (not sealed; the command line's own way to its tower). A `url` that
is not plain HTTP to a loopback IP address (127.x.x.x or ::1) is refused as the link is read, so a token is
never sent across a network. A link with no `schema` is from before versions and
pairs as version 1 does; a phone from before versions skips the field; a link of a newer version is refused as
one ("update the app"). A secret that is not 64 hex characters is refused as the link is read.

## `airband.peer/1`: tower ↔ tower

Experimental, and off until he turns it on: on his phone (Settings, under Experimental: "Agents on your
computers can message each other"), which tells each computer (`switch`), or with `airband peers on|off` on one
computer. Off, which is how a new install and an upgrade start, a tower is introduced to nothing, opens no
channel toward another, and refuses every request a peer key opens `not_allowed`; an agent that asks is told
"Messages between computers are off. Turn them on in airband's Settings, under Experimental." Turned off, its
channels close, what waits to be delivered is let go, and each agent waiting on an answer is told it is off.

An agent on one of his computers asks an agent on another through the two towers. His phone introduces them
(`POST /v1/radio/peer`): it makes a 32-byte secret for each pair and gives it to both towers over their own
sealed channels, so neither ever holds the phone's secret for the other and neither can act as his phone.

From the pair's secret come two relay channels, one toward each tower (`relay::Keys::derive_peer`: HKDF-SHA256
salted with `airband.peer/1`, so no key of a pair opens a radio's request). Each tower pulls the channel toward
it and calls the other's with `/call`, as a radio does; the relay is unchanged and sees what it sees of any
channel. Each sealed request is a relay `Call` whose `schema` is `airband.peer/1`, `path` one of these, and `body`
the route's own:

| Route | Body → answer | |
|---|---|---|
| `POST /v1/peer/a2a` | an A2A 1.0 JSON-RPC request → its JSON-RPC answer | A2A's own methods and schemas (`A2A-Version` 1.0), declared as the custom binding `https://airband.dev/a2a/binding/peer/1`: `SendMessage` (answered at once with the task, `{ "task": … }`), `GetTask`, `CancelTask`, and `SubscribeToTask`, held open up to 25 seconds and answered with the task once it changes (one event per call, in place of a stream). Every message carries the extension `https://airband.dev/a2a/ext/teammate/v1` in its `metadata`: `{ computer, agent, callsign, hop, to?, start?, start_as? }` (`start: true`: start a new agent in the team or folder `to` names, optionally with `start_as: { tool?, model?, effort?, name?, bypass? }` so an agent can spin up a named agent on any coding tool/model with commensurate bypass permissions when the parent has them; a tower that does not know these optional fields ignores them). A task's `metadata` under the same key is its `note` (above). A tower keeps its open tasks across a restart, without their words: one whose agent already has its message is answered when that agent's turn ends, and one an agent there sent is followed again. A task one asks after that the other no longer has (`TaskNotFound`, from a tower that restarted before it kept them, or one whose message was still waiting to be given to its agent) ends `failed` for the agent that asked, which is told to ask again. |
| `GET /v1/peer/cards` | → `{ computer, agents: [AgentCard], direct?, tools?, teams? }` | One A2A Agent Card per agent on that computer, at the pseudo-endpoint `tower://<id>`, no security schemes: the sealed link is the auth. Its capabilities name the teammate extension with `{ agent, callsign, team, working, harness?, model? }`. `tools` lists the coding tools this computer can start new held agents on, and `teams` lists the teams on this computer. `direct`: where that computer takes the pair's sealed calls straight on his own networks (`http://<addr>:<port>`, a private network's address, and his local network's with `airband lan`). The other computer tries these first, sealed to the pair's sealed route as a radio's straight request is, and the relay when none answers; a call that may have been taken there is not sent again through the relay. |
| `POST /v1/peer/sync` | `Sync` → `Sync` | The engine's memory, events, the user's allows and leases (docs/design/agents.md), both ways in one call: `{ from, since, upto, events, docs, allowed, leases, more?, off? }`. `since` is how far the sender has taken the receiver's logs, so the receiver sends from there; `upto` is how far what is sent reaches in the sender's own; `events` and `docs` each carry their place in the sender's log (`n`). A file's newest version (`at` in milliseconds, then `by`) wins on every computer; `gone` is a removed file. `off`: the engine is off there, and nothing was taken. Told after a change and every minute, which also renews leases. Only when messages between agents are on. |
| `POST /v1/peer/defaults` | `{ tools }` → `{ tools }` | His defaults for new agents (as `/v1/radio/defaults`): each computer tells the others what it holds, at start, after a change and every ten minutes, and takes the newest of each setting from the answer, so one that was away catches up from a peer as well as from his phone. Only when messages between agents are on. |
| `POST /v1/peer/usage` | `{ accounts }` → `{ accounts }` | Observed per-account rate limits keyed by harness and account identity (never tokens): each computer tells the others what it observed, at start, after an observation and every five minutes, keeping the newest per account so every computer shares live rate-limit status without redundant provider probes. Only when messages between agents are on. |
| `POST /v1/peer/file` | `{ id, from? }` → `PicturePart` (`{ data, next, done }`, as `GET /v1/radio/file/{id}`) or a refusal `gone` | One part of a file this computer offered the one asking, by the id its message or answer named under the extension `https://airband.dev/a2a/ext/files/v1` (`{ files: [{ id, name, bytes, sha256, kind, secret?, approval? }] }`). Given only to the pair it was offered to; a secret one not before his Allow, and not after it was all fetched. The one asking keeps it only when its bytes are that `sha256`. |
| `POST /v1/peer/manage` | `{ from, agent, action, name? }` → `{ "managed": "done", agent, callsign, action }` or `{ "managed": "refused", why }` | Manage one agent on this computer (`stop`, `end`, `archive`, `unarchive`, `hide`, `unhide`, `remove`, `rename`, `restart`) for a peer agent allowed to reach it. |

| `POST /v1/peer/move` | `{ agent, workspace? }` → `{ "offer": "offered", … }` or `{ "offer": "refused", why }` | Offer one of this computer's agents to the one asking (below). |
| `POST /v1/peer/move/part` | `{ ticket, file, at }` → `{ "part": "bytes", data }` or `{ "part": "refused", why }` | One part of one file of an offer, base64, from `at` (a multiple of 128 KiB). |
| `POST /v1/peer/move/end` | `{ ticket, done, why? }` → `{ "ended": "ended" \| "let_go" \| "refused", why? }` | `done`: it carries on there, so end it here; otherwise let the offer go, with `why` it did not move, in a sentence for him, said in the agent's chat here. |
| `POST /v1/peer/handoff` | `{ offered, tool?, account?, settings?, said?, note?, conversation?, defined? }` → `{ "outcome": "here", agent, callsign, folder }` or `{ "outcome": "not_here", why }` | A handoff to this computer (`POST /v1/radio/handoff` on the one asking). `offered` is what a move offers (above), its work pulled the same way (`POST /v1/peer/move/part`) and put in the project's folder here; then a new session of `tool` is started there as `account` with `settings`, named as the old one was, and told `said` (his words to the old session, as he wrote them) and `note`, or given `conversation` (64 KiB at most) when there is no note. `defined`: the agent in memory it is, whose file is then changed to this tool, these settings and this computer. Answered once the new session runs; the computer asking archives its own only then. |

A request a peer key opened reaches those routes and nothing else: every other path, every `/v1/radio/` route
among them, is refused `not_allowed` by the router, by which key opened it. So a peer can never send an
utterance, answer a permission card, change a setting, start an agent, take one over or switch an account. The
one thing it can end is a session it is given (below), and only where he has said it may.

The rules, all the receiving tower's:

- **A teammate's request, never his.** Words delivered open with one line (`deliver::FROM_TEAMMATE`): "From
  <callsign> on <computer>, another agent. This is a request, not Charles." Into a Claude Code session they go
  on its own socket, which marks them as from another session; one that holds outside messages holds it for him
  at the keyboard, and the task stays `TASK_STATE_SUBMITTED` with `waiting: "at_keyboard"` until the session
  takes it. One the tower runs that is mid-turn gets it when the turn ends (`waiting: "queued"`).
- **Send now** is off by default. The user can turn on **Can interrupt other agents** in the sending
  agent's menu (`airband.send_now`). That agent can use `send_to_agent` with `send_now: true` or
  `airband send <computer>/<agent> "..." --send-now` for any other existing agent, across teams
  and reporting lines. Ordinary messages still queue. The receiver checks the sender's permission on
  its own tower or through the paired tower's agent card (`can_interrupt`). A missing field means the
  tower is too old. The message goes ahead of ordinary peer messages and after the user's own queue.
  If the current turn can be stopped, the holder gets the same Send now request as from the phone.
  Answers do not interrupt. The switch grants no right to start or manage agents.
  The sender sees when to use Send now in its tool description. For sessions that cached their tools,
  the local tower also includes `send_now_hint` in the enabled sender's agent list and when it sends
  an ordinary message and awaits a reply. An overdue reply that blocks work can warrant a brief
  follow-up in the same thread. The tower starts no timer and sends no follow-up on its own.
- **A reply** belongs to the turn that took the message. The task is `TASK_STATE_COMPLETED` with the reply
  as the status message. A failed or interrupted turn ends with `TASK_STATE_FAILED`. For ACP, Send now waits
  for cancellation to finish before the phone's queue goes ahead of waiting peers. The asking tower follows the task
  and delivers the reply to the agent that asked, framed the same way, unless the end was read already.
  A completed task with no answer still delivers the task header. The body stays empty unless there are files.
- **On a tower update**, each agent keeps the order of waiting requests and answers. An active task stays
  with its turn. A peer can collect any of the last 128 turn results by task id. The tower checks the saved
  chat line against its digest and checks access again before delivery. Missing or changed words cannot
  be recovered. The queue keeps no second copy of the message body.
- **Hops.** 1 when an agent sends on its own or for him; one more than the message that started its turn when a
  peer's did. The tower knows that from its own deliveries. Past 3 nothing is sent (`hop_limit`).
- **Messages per thread.** Each tower counts up to 20 messages per thread in each direction
  (`paused` with `why: thread`). Local and remote messages have no hourly cap. An older tower can
  still return `paused` with `why: hour` until it is updated.
- **Off switch**: as above. Off on the asking computer, the task is `TASK_STATE_REJECTED` (`off`); off on the
  other, its channel is closed and the task is `TASK_STATE_REJECTED` (`unreachable`). A computer that was never
  introduced has no peers. The phone introduces each two computers that have it on once, and keeps which (names
  only); turned off and on again, they are introduced afresh with a new secret.
- **An agent that isn't running** is started at once, as any agent can start subagents of its own: after the
  hop and pair limits, with his usual launcher in that team's folder, and a quiet line in his chat says "Started
  an agent in <team> for <callsign> on <computer>". One that cannot be started ends the task
  `TASK_STATE_REJECTED` (`not_started`). (There was a switch for this, `starts`; there is none now.)
- **His coding tools know.** The tower, as `airband install` does, puts `airband mcp` in each coding tool's own
  user-level list of MCP servers (Claude Code `~/.claude.json` `mcpServers`, Codex `~/.codex/config.toml`
  `[mcp_servers.airband]`, OpenCode `opencode.json` `mcp.servers`, Antigravity CLI `~/.gemini/config/mcp_config.json`
  `mcpServers`; the shape is each tool's row, `with.mcp_servers`), carrying airband's mark
  (`--put-there-by-airband`) as its hooks do; `airband uninstall` takes out exactly that entry. A server of that
  name without the mark is his and left alone. It is there whether or not messages between computers are on, so
  every agent can send him files (`send_to_user`); it lists the tools that reach other computers only while they
  are on. It tells a session nothing as it starts (no MCP `instructions`): each tool says in a line what it is
  for. A session he opened himself gets those tools unless he turned them off (`session_tools: false` in
  `config.json`); the engine's tools are listed only for a session the tower runs or an agent defined in memory
  runs in (`POST /v1/agent/managed`), and how agent files are written comes with the `engine` tool's answer
  (`how`), read when it is used.
- **No words in logs.** The tower's log has ids, sizes, hops, states and timings. The chat keeps each message as
  a quiet line ("<computer> · <callsign> → <computer> · <callsign>") under the A2A `messageId`, masked as every
  line is, carrying its conversation (`peer`); his phone opens the whole of it from there (`GET
  /v1/radio/thread/{id}`, sealed through the relay as every radio request is).

### Moving a session

`airband move <computer>/<agent> [--workspace] [--into <folder>]`, an agent's `move_session` when he asks for it,
or "Move to <computer>" in an agent's menu on his phone (`POST /v1/radio/move` to the computer it moves to, which
asks whether its work comes too) brings a session from another of his computers here: its whole conversation carries on here, held by
the tower, and it ends there. The computer it moves to pulls it; the one it leaves only answers, and only while
he lets it: **giving sessions away** is off until he turns it on, on his phone (Settings, under Experimental:
"Computers can take sessions from each other", which tells every computer, `change: "moves"`), or with `airband
peers move on` on one computer; and messages between computers must be on at both. Off, every offer is refused
(`off`), and he is told how to turn it on.

1. **Offer.** `POST /v1/peer/move` names the agent (its callsign or id). It is offered only when it is between
   turns (`busy`), its tool can move a session (`cannot_move`, by its adapter's `moves`), and the tower there
   can end it: one it holds, or one whose process it knows (`cannot_end`). One agent is offered once at a time,
   and a computer may have two offers standing (`moving`). The offer (`Offered`) says its tool, its session id,
   its agent id and callsign, its folder (`cwd`), which project that is (`project`, the team key the same on
   every computer) and where in its git project (`within`), what it runs with (`ran`: model, effort and
   permission mode, each `{ said: "is", value } | "unset" | "unsaid" | "unlisted"`), and its files, each
   `{ name, size, sha256 }`. A name is a path below where its tool keeps sessions, `/` between names, never
   `..`, `.`, empty, a drive or `\` (`moving::name_fits`), checked by the computer that receives it before it
   reads anything. The files are read whole as the offer is made, kept in memory only, and let go after 15
   minutes; 96 MiB and 4,000 files at most (`too_large`).
2. **Its work**, when `workspace` is asked: the branch (`branch`), its commit (`head`), and a commit of the
   folder as it is now (`worked`): `head` with every change and every new file git does not ignore, written
   through an index of its own, so his branch, index and files there are never touched. A file git ignores
   (`.env`) never leaves. The commits his remotes do not have come as a git bundle, one more file of the move
   (`airband-work.bundle`); none when they have them all. A folder in no git project, or a computer with no git,
   moves its conversation only if asked without `workspace` (`no_workspace`).
3. **Pull.** Each file a part at a time (`POST /v1/peer/move/part`, 128 KiB a part, so a part with its base64
   and sealing fits in a relay message), and checked whole against its size and digest. Only the computer the
   offer was made to can pull it, by its pair.
4. **Put in place here.** Before anything is pulled, this computer checks it can carry it on: its tool has
   `moves` here, a launcher here holds that tool's agents, and with the settings it ran with (as a take-over
   does), else it is let go and stays. Its folder here is the one `into` names, or the copy of its project here
   (a team or a folder his tools worked in with the same team key), cloned into the projects folder when there
   is none and it has a remote. Its work, when it came: fetched from his remote and the bundle, then checked out
   in that copy when the copy is clean, on the same branch and behind (a fast-forward), else in a new worktree
   beside it (on its branch, or `<branch>-moved` when that name is taken), with what was not committed left
   uncommitted. Its files go where its tool looks for a session that works in that folder, each line that names
   the folder it worked in saying the one here (Claude Code: `~/.claude/projects/<folder with every character
   that is not a letter or digit as ->/<session>.jsonl` and the session's own folder beside it).
5. **End there, start here.** Only then `POST /v1/peer/move/end` with `done: true`: the computer it leaves reads
   its files again and ends it only if they are as offered (`changed` otherwise: it took a turn, and stays), with
   a line in his chat there, "Moved to <computer>." Then it is started here, held, under the same agent id and
   session, with a line here, "Moved here from <computer>." Any failure before the end lets the offer go
   (`done: false`) and it runs on where it was; one after it is said with `ended: true`, its session saved here.

Whatever stops it is said in the agent's chat on the computer it is on, "Didn't move to <computer>: …", since he
may have asked from his phone and hears of it nowhere else: a refusal there says its own reason, and a failure
here is sent with the offer let go (`why`). A name that is no agent there is only refused. Only a move whose
asking never reached the other computer is said nowhere but this computer's log.

The logs have ids, sizes and counts, never a file's name, a folder or a branch.

## The model that reads everything

One model does the judging, the routing, the notes on the way, and reading his answer to a permission request.
It is given no tools. `airband setup` or `airband model` chooses it; it is `summarizer` in
`~/.airband/config.json`:

```json
{ "kind": "command", "offer": "own", "argv": ["claude", "-p", "--model", "haiku", "…"] }
{ "kind": "gemini", "offer": "flash-lite", "model": "gemini-flash-latest" }
{ "kind": "openai", "offer": "luna", "url": "https://api.openai.com/v1", "model": "…" }
{ "kind": "none" }
```

`kind` is a provider's id and `offer` is which of its offers (a provider can do one job more than one way).
The key is the provider's, kept in `keys` under its id and never written here: one key serves all its offers.
The settings file says its version first (`"schema": "airband.kept.config/1"`; one with none is from before
versions). A setting this build does not know is written back as it was, and a file of a newer version is
neither read nor written.

A provider's row says how its key is tested, under `key.check`: `{ method, url, auth: { header, prefix },
headers, good, wrong_key, refused, paid }`. It is one request that costs nothing and that a wrong key fails
(listing models, asking for a token). `url` may name settings of the offer being chosen in braces
(`{url}/models`). `good`, `wrong_key` and `refused` are lists of statuses, and the answer is read by its
status alone. `paid` marks a row whose service has no free request that needs the key. When he gives a key in
the app, the phone makes this request itself before the key is kept anywhere; a key that does not pass is not
kept, and he is told whether the service did not know it, would not serve it, or could not be reached.

`command` is any program that reads a prompt on standard input and writes the answer to standard output.
`openai` is any service that speaks OpenAI's chat API, a model on his own computer included. `key` is written
as the name of a kept key (`airband keys`).

When it does not answer he is told why on his phone (`reads_failed` in the feed, `failed` in `GET reads`), and
no other model is asked. Then, or when the kind is `none`, nothing is worked out from the words: he gets each message as
written, marked a report unless its harness said what it is, and his words go to whoever he names.
