# Airband: architecture

Airband is a group chat with your agents and a phone line to them. Agents report in when they stop; a dispatcher
decides what is worth your attention and who your reply is for; you read or hear a line or two and answer in a few
words. This page is the map: what each part owns, and where a new thing goes.

## The rules

Every rule lives in the Rust core. Everything else is an edge. An edge turns something outside into one of
three versioned protocols, or one of them into something a person can see or hear. Edges decide nothing: not order,
not importance, not who a message is for, not when to retry.

Nothing is decided by matching his words. A model reads what he says. When no model answers, nothing is read
into them: with one agent and no way to start another they can only be for that one, and otherwise he is asked.
The only things read by rule are a radio's own buttons (sent as typed acts, never as words), tags that name an
agent, and the shape of a credential.

```
 agents ──▶ adapters ──airband.agent/1──▶ ┌────────────┐ ◀──airband.radio/9──▶ radio core ──▶ hosts ──▶ you
 (any harness, any model, any job)        │ the tower  │      (sealed: straight, or        (phone, terminal,
 agents ◀── delivery kinds ◀───────────── │ dispatcher │       through the relay)           car, desktop)
                                          └────────────┘
```

## How the rules are kept

The compiler keeps some of them, so they cannot drift:
- `clippy.toml` refuses the raw file calls that read or write a file's contents or make and remove files
  (`std::fs::write`, `read`, `read_to_string`, `rename`, `remove_file`, `create_dir`, `create_dir_all`,
  `read_dir`, `remove_dir_all`, `File::open`, `File::create`, `OpenOptions`), every way into the HTTP library
  (its request functions and methods for each verb, `run`, making a client or its configuration, sending a
  request built elsewhere through it) and holding its client, configuration, body or error type, and hand-built
  JSON (`serde_json::json!`). Files go through `airband_io::files` and the network through `airband_io::http`,
  whose `Client`, `Ask`, `Response`, `Body` and `Error` are its own, so the library is named nowhere else; our
  own bodies are typed. Inside `airband-io` too only those two modules say they may. A module that is an edge by
  nature (another tool's files or protocol, a service's request body, a download, the relay's folder store) says
  so at its top with `#![expect(..., reason = "...")]`, and that list is the whole of the exceptions. Tests may do either. Not
  refused: reading a file's facts (`metadata`, `canonicalize`), setting its permissions (`set_permissions`), and
  the one `fs::copy` with which `airband install` copies itself.
- `clippy::let_underscore_must_use` is on in every crate that is ours (not `uniffi-bindgen`, which only runs the
  library's generator): a result is used or let go with `.ok()` in plain sight, never dropped with `let _ =`.
- CI fails if `airband-core` depends on an HTTP client or touches files.
- The docs are held to the code (`crates/airband-cli/tests/docs.rs`, run with the unit tests): a test fails when
  one names a file or folder the repository does not have, a route under `/v1/radio/` or `/v1/agent/` the core
  does not have, or a protocol version newer than the build speaks, and when `docs/protocols.md` leaves out a
  route of the radio or agent protocol.

## What each part owns

| Part | Where | Owns | Must not |
|---|---|---|---|
| Protocols and rules | `crates/airband-core` | The three protocols' types; callsigns; who a tag means; the acts a radio's buttons send; what can be said aloud; masking credentials (`redact`); pairing links; the relay's sealing | Do any I/O. It has no HTTP client and reads no file. Everything here is tested directly. |
| Edges | `crates/airband-io` | Files written whole (`files`); a file of ours kept and what happens when it is damaged, decided once (`kept`: set aside, or left as it is with every save refused); another tool's file, never set aside or written over when unreadable (`foreign`); the HTTP client and reading a service's status (`http`); the catalogue fetched and kept (`catalog`); every program a process starts, given its standard input, output and error and nothing else it has open (`child`) | Hold a rule of the product |
| The tower | `crates/airband-cli/src/tower/` | What is remembered and the rules about it (`state`), events in (`intake`), importance and wording (`judge`), recipients and controls (`route`), permission (`permit`), reaching agents (`deliver`) and what a tool that took his words says later of them: held at his computer, let in, turned away (`handed`), starting new ones (`launch`), running them itself (`held`), which team one belongs in (`place`), call mode's queue (`pump`), the routes (`http`, each handler thin), what it reaches outside itself through, each a trait (`edges`), the relay connection and sealed requests (`relay_link`), waking his phone (`push`), and the jobs it keeps doing, each by name (`tasks`). The list of every module, with what each holds, is at the top of `tower/mod.rs` | Have a rule that depends on which harness an agent runs in or which client is asking |
| Adapters | `crates/airband-cli/src/adapters/` | Turning one harness's notifications into `airband.agent/1` events, and setting that harness up to send them (`airband install` asks each adapter) | Hold a harness up, or decide anything |
| The radio | `crates/airband-radio` | The whole client side. `desk`: every paired computer as one, what is waiting and done, where his messages go, who has the floor on a call. Under it, per computer: reaching the tower (`link`), the call loop (`call`), sending over bad connections (`outbox`), what is kept on the device (`store`), sound in and out (`voice`, `ears`), and what he says kept from first sample to last until his computer has it (`takes`). His own line is in the chat from the moment he sends it, under the id his computer's chat will give it, with his files as they look on the phone; a take-over or a poke says how it went on the screen until it is done (`desk/takeover.rs`, `desk/poke.rs`). What the tile outside the app shows (Home Screen, lock screen, a car's dashboard), from the chat and from each notification as it opens, kept in the folder the app shares with its extensions (`tile`) | Draw, make sound or capture it |
| Hosts | `apps/apple`, `apps/windows`, `crates/airband-cli/src/terminal.rs` | Drawing the view the desk gives, playing and capturing audio, keeping pairing links and a speech key of his own safe | Decide order, routing, retries, or what counts as waiting or done |
| The relay | `crates/airband-relay` | Passing sealed bytes between a radio and its tower; remembering which channels exist; handing a sealed notification to a push service. Behind its `admin` feature (on by default): the admin page, the waiting list it reads and the TestFlight invites it sends | Hold a pairing key or read a message |
| Deployment | `infra/`, `.github/workflows/` | Running the relay: one small server in us-west-2 with DynamoDB behind it (`AirbandRelayUs` in `infra/cdk.mjs`, what runs on the server in `infra/host/`), deployed by `deploy-relay.yml` on a push when what changed since the last deploy that answered (the `relay-deployed` tag, moved only by a deploy) touches what the relay is built from, as cargo says (`scripts/relay-sources.py`) | |

## Where a new thing goes

| You want to add | Do this | Touches |
|---|---|---|
| Another agent tool (a CI bot, anything that does work and stops) | No code: call `airband report` from whatever it can run. | Nothing |
| Another coding tool with an adapter of its own | Its row (one file in `catalog/tools/`), one folder `adapters/tools/<tool>/` holding everything of that tool's (a `mod.rs` whose `ADAPTER` is a `Harness` made of the parts the tool has, its account code, its tests and fixtures, a `golden.rs` holding it to what it made of real-shaped fixtures), and two lines registering it in `adapters/tools/mod.rs` (its `mod` and its entry in `HARNESSES`). Nothing outside its folder and its row names it: shared code and shared tests use made-up tool ids. It says only what the tool has: its hook events (the shared installer in `adapters/hooks.rs` puts them in the tool's file), or how to watch its server, and how his words get into one of its sessions. A request for leave is worded by `leave::what` (the row's words for the call, filled, or nothing; with none, the tool's own) and put by `leave::ask`, which owns the length rules for every tool. A tool whose sessions take his words on a socket gives its own `socket::SocketWay` (the lines written and what is read back); the tower opens and listens, and knows no tool's lines. Its row in `catalog/tools/` says what it is called and how it is started. | `adapters/`, one row |
| A coding tool that speaks the Agent Client Protocol, started from the phone | One row in `catalog/tools/`: `{ id, name, maker, launchers: [{ name, held: { by: "acp", program: […] } }] }`. No code: the holder's ACP driver (`acp.rs`) runs it and reports for it. The rows are compiled in; a catalogue fetched later can rename a tool and never change or add a program. | One row |
| A launcher of his own (another way to start a tool, or a tool airband has no row for) | An entry in `launchers` in `~/.airband/config.json`, under a name of its own: the `harness` it starts, and either a command (`argv`, with `{cwd}`, `{task}`, `{project}`, `{session}` filled in) or `held` (`by: lines` with the line templates, or `by: acp` with the program). The file holds only his own; the ones that come with airband are never written there. | Config only |
| The models and efforts he can ask a new agent for ("with fable high, …") | For a program started with arguments: `models`, `efforts`, `with_model` and `with_effort` on the launcher, and one he names that the row does not list is refused in words. The routing model names the model he heard, never a launcher; which launcher starts it is a rule (`launch::starter`): the tool he named if it offers it, else his usual launcher if it does, else the one launcher that does, else he is asked which, by the tool's name, and his answer starts it. An agent that speaks the Agent Client Protocol lists its own when a session opens (its settings of the protocol's kinds `model` and `thought_level`): its holder passes the two lists to the tower, which offers what the tool last listed (nothing until one of its agents has been started on this computer), and sets what he asked for before the agent is said to be there. One the agent does not have starts nothing, and he is told. | The row, or nothing |
| A computer model the phone does not draw by its shape | Its model identifier, exactly as its system gives it (`hw.model`), in the row of `catalog/machines/` for its shape. A later copy of the catalogue can add one with no new build; one this build lists keeps its shape. | One row |
| Another way to drive a held program | A kind of `Held` in `airband-core/src/tools.rs`; its `By` in `hold.rs` and its driver beside the two there are (lines in `hold/holder.rs`, the Agent Client Protocol in `acp.rs`); and how the tower starts a holder for it (`tower/held/starting.rs`). The tower says the same typed lines to every holder (`hold::Tell`) and asks it where it has got to (`hold::State`). | Four files |
| Another way to reach an agent (an HTTP callback, a queue) | A variant of `Deliver` in `airband-core/src/agent.rs`; its arm in `tower/edges/deliver.rs`. A tool that takes his words in a way of its own needs neither: `Deliver::Harness` and the adapter's `deliver`. | Two files |
| Something else an agent can report (a file, a cost) | A variant of `Event`. | `agent.rs`, `tower/intake.rs` |
| Permission prompts from another agent tool | No code: `airband report … permission "<what>"` and act on its exit code (0 allowed, 1 refused, 2 not answered, 3 it could not ask). Or, for a tool with hooks, its `Hooked::permission`: one function from its notification to a `PermissionAsk` (worded by `leave::what`, put by `leave::ask`) and, for a tool that also settles the prompt itself, a watch on the record it writes of how the call came out (`settled`). What the hook prints back is shared (`hooks::decision`). An agent held through the Agent Client Protocol needs none of it (`acp.rs`). | `adapters/` only |
| The commands and skills of another coding tool, for the list the phone offers after "/" | One function in its adapter (`Harness::commands`, in `adapters/tools/<tool>/commands.rs`): the list the tool itself gives for the agent's folder (what an ACP agent lists in `available_commands_update`, which its holder passes on; or the tool asked directly, as Claude Code's `initialize` is), each given its kind and where it comes from by the files the tool reads them from (`adapters/commands.rs` reads frontmatter and folders), and the files and folders whose change means it must be asked again. Its row's `commands` block says what the tool calls them (the list's heading, and each kind). Whether one runs from the phone is how the agent is reached, never the tool's: only a held agent takes his words as a turn of his own with nothing in front (`commands::runs_by`). The tower keeps each answer until a watched file changes (`tower/commands.rs`); the phone core filters it as he types (`desk/slash.rs`). Spoken words to one agent are read by the model against its runnable list (`tower/route/command.rs`). | `adapters/`, one row |
| Accounts for another agent tool (several logins, switched while sessions run) | Its row's `logins`: the places its login is kept (copied whole, `adapters/logins.rs`), or its account service (`logins.oauth`, `adapters/logins/oauth/`: saved logins refreshed, allowances shown). No code of the tool's own. | the catalog only |
| What an agent is doing right now, and its model and effort | No code: `airband report … doing "<text>"` and `… model "<name>" [effort]`. Or one function in its adapter (`glance`). | `adapters/` only |
| Progress notes, what he types at an agent's own keyboard, and which team it belongs in, for another agent tool | One adapter function each: `steps` (the labels of its steps since a moment), `told` (his prompts, with any pictures he pasted), `touched` (the files and commands of its latest steps, from which a model says which project the work is part of, in `tower/place.rs`). | `adapters/` only |
| Another model, or no model | `airband setup`, or `summarizer` in the config. When it does not answer he is told on his phone why (`providers::Trouble`, `Feed.reads_failed`) and gets each message as written; no second model is asked. A new service is a row in `catalog/providers/`; a new way of asking one is an interface in `airband-core/src/providers/` and its arm in `tower/judge/models.rs`. | Config, a row, or two files |
| A better judgement of what is worth showing | `tower/judge.rs`. Try it with `airband triage < message.txt` on real messages first, then measure it against the build before with the summary eval (`tools/evals/run.py`, scored against `tools/evals/rubric.md`). | One file |
| A better guess at who a reply is for | `tower/route/understand.rs` for the model's reading; `airband-core/src/routing/` for tags | One of two files |
| Something else a button can tell the tower (mute, today) | A `Control` in `airband-core/src/routing/tags.rs` and its arm in `tower/route/utterance.rs` (`controlled`). A radio's button sends it as `Act::Control`, never as words. | Two files |
| Another client (Android, Windows, a watch, a car) | A host: implement `DeskHost` (thirteen calls: four for raw audio, `changed`, `status`, `note`, `hearing`, `words`, `watching`, `device`, `run_model`, `vault`) and `Vault` (bytes under a name where the system keeps secrets: read, write, delete) over the bindings `crates/uniffi-bindgen` generates, draw `Desk.view()`, and keep the links with `pairing_links` and `keep_pairing_links`. The Swift one is `apps/apple/Sources/RadioModel.swift`; the C# one, `apps/windows/Airband/Radio.cs`. What only a desktop draws (the grid, its own notifications, team colours, its words) is decided once in `airband-radio/src/desk/desktop.rs`. `terminal.rs` is a single-computer host on `RadioHost`. | A new folder under `apps/` |
| Another transport to the tower (a local socket) | A variant of `Route` in `airband-radio/src/link.rs` | One file |
| What happens in the demo (the pretend computer someone with none paired can try) | Its lines, in `airband-radio/src/demo/script.json`. What it answers to each request of the radio protocol is `demo.rs`, which decides and says what the tower does by the same rules (`airband-core/src/radio/rules.rs`); when it is in his list of computers is `desk/demo.rs`. The desk treats it as any computer but one capability, `Origin::his` (it is told nothing about this device). `airband-core/src/radio/contract.rs` is one script both the tower and the demo must answer the same; what the demo does not do as the tower does is listed at the top of `demo.rs`. | One file |
| Another push service (Android's, a desktop's) | A variant of `PushService` in `airband-core/src/relay/push.rs`, a struct beside `Apns` in `airband-relay/src/push.rs` and an arm in `Push::send`. The client opens the notification with `open_notice` and reports its address with `Desk.set_push`. | Two files, and the client |
| Something else a client can ask | An `Endpoint` in `airband-core/src/radio/wire.rs` (its path, method, query, body and answer), its handler in `tower/http/`, a method on `Radio` | Three files |
| Another place to keep relay data | A type that implements `ChannelStore` in `airband-relay/src/store/` (beside `folder.rs`, `postgres.rs`, `dynamo_store.rs`), chosen in `airband-relay/src/store.rs`; `Store` is a `Box<dyn ChannelStore>` | Two files |

If a change does not fit a row, it is probably a new protocol field. Add the field as optional, with its absence
meaning "not said", and peers of the same version keep working; one a peer of that version would misread is a
new version, which the tower answers in each version's own shape (`docs/protocols.md`, "Compatibility").

## Settings and keys

`airband setup` asks what makes summaries and tries the choice with a real call. Until he has chosen, every
computer with Claude Code on it (its folder, and its program on the tower's PATH) reads with Claude Haiku through
it (`config::usual_reader`, applied as the settings are read; the next change to them writes it), on a Mac, Linux
or Windows alike. A "none" he chose is kept apart from never choosing (`summaries_off`, `config::ReaderChoice`)
and is never replaced. What listens and what speaks are chosen in the app and run on the phone: nothing of
either is set or done on the computer.
A provider is one file under `catalog/providers/`: what it can do, whether it needs a key, and what else it
has to be told.

A key is kept once in `keys` in `~/.airband/config.json`, under its provider's id; what uses it (the summarizer)
is read with its provider's key and never writes it. `airband keys` lists keys by name and use and never shows one.

No secret is written in that file. Each is a `config::Secret`, which is written only sealed: as the name it is
kept under (`{"kept": "<name>"}`), with the secret itself kept encrypted (`vault.rs`), in one of two stores behind the same calls (`get`, `put`, `settle`, `strengthen`):

| Store | Used by | Encrypted with |
|---|---|---|
| The login keychain, one item | a build signed with a developer certificate (`scripts/sign-mac.sh`) on a Mac | his login password, by the system. Read without a prompt only by the same signed program |
| `~/.airband/keys.sealed`, under his own | Windows; Linux where the session's bus has a login keyring (the Secret Service) unlocked | Inside the machine's seal (below), the keys sealed again (`vault/held.rs`): on Windows by the Data Protection API for him alone, which opens them only in a session he signed in to with his password, PIN or face (at the computer, over Remote Desktop, the task that starts airband at sign-in; not SSH signed in with a key, nor a service); on Linux with ChaCha20-Poly1305 and a key kept in his login keyring, given only while it is unlocked. Version 2 of the keys (`airband.kept.keys/2`) |
| `~/.airband/keys.sealed`, the weaker form | a Linux server with no keyring, an unsigned build on a Mac, and Windows until the tower first starts there (below). A signed build whose keychain will not take the keys says so and keeps nothing; a machine with no id of its own keeps nothing either | ChaCha20-Poly1305, with a key made from the machine's own id and a salt beside the file. A copy on another machine opens nothing; but the id is no secret, so anyone with a copy of the folder and the id can, and so can any program running as him. `airband keys`, `airband status`, setup and the tower's log say so, and why |

Keys sealed by the id alone (by an airband from before, or where nothing of his own was there) are sealed again
under his own when the tower starts where it can (`vault::strengthen`), and by any change of them made there:
written beside the file, read back, and only then put in its place, so a step that fails leaves the file as it
was. The saved Claude Code logins (`logins.sealed`, `vault::seal_apart`) are sealed again the same way. Once under
his own, the keys are never sealed by the id alone again: where it will not open them, what needs them says why
and what to do, and the tower on Linux waits for the keyring to be unlocked rather than stopping. An airband that
reads the keys only up to version 1 sees version 2 as newer: it neither reads them nor writes over them, and says
to run the newer airband. (One from before keys had versions would take the file for damaged.)

The loopback token, which hooks and commands on this computer show the tower, always stays in the settings
file: it opens nothing from outside, and a shell over SSH cannot read the keychain.

## Agents the tower runs

The tower can only leave an agent he started in a terminal a message from outside. One started through a
launcher with `held` is a process whose input the tower holds, so his words are its own turns, it can be
stopped, and what he says while it works waits until it stops (`tower/held/`). Each runs under
`airband hold`, a process apart from the tower, so it goes on while the tower restarts.

`POST takeover` ends a terminal session and carries it on as a held one, with a held launcher of the agent's own
harness, and with the model, effort and permission mode it ran with, each read from its tool's own records by its
adapter (`Harness::ran`); one that cannot be read leaves it in its terminal (`held/carry.rs`). The other way:
`POST giveback`, or his carrying a held session on in a terminal himself, makes it his terminal's, and its held
copy is ended once it is between turns (`held/back.rs`). A holder tells the program it runs that it is held (`AIRBAND_HELD`) and, when the program is not
started under the id the tower gave it, that id (`AIRBAND_HELD_ID`) (`tower/held/starting.rs`; each name once,
in `vars.rs`). `airband hook` then puts the `held` delivery on every event, drops a title the tool made up, and
reports under that id (`adapters/mod.rs`, `as_held`).

## The engine

Always on, wherever the tower runs (docs/design/agents.md): an agent runs only once the user allows it. Nothing of the work is modelled:
an agent that keeps going is one markdown file in memory, `agents/<name>.md`, its settings (TOML between `+++`
lines: name, folder, home computer and those that take it over, coding tool, session, triggers) and then its
charter in the user's words. Agents write these with their own file tools when asked; the tower puts each new
or changed version to the user on a card, and only that version, once allowed, runs.

- **Memory** (`tower/engine/memory.rs`): the markdown in `~/.airband/memory`, looked at every fifteen seconds; each
  change is a version, and the newest version of a file wins on every computer. Searched with SQLite's full-text
  search (`recall`).
- **Events** (`tower/engine/bus.rs`): a topic and words, from the tower (`run.done`, `run.failed`), an agent
  (`publish_event`) or a script (`airband engine event`); kept three days. Agent failures stay local. A worker’s
  failure reaches its lead once through `needs.<lead>`.
- **Agents** (`tower/engine/agents.rs`): each held by one computer at a time, its home or, while that one is
  away, the next in its list that is there, by a lease renewed every minute; given back when its home returns.
- **Between computers** (`tower/engine/sync.rs`): memory, events, the user's allows and leases on each pair's
  sealed channel (`/v1/peer/sync`), after each change and every minute, each side keeping its place in the
  other's logs.
- **Runs** (`tower/schedules/`): the computer that holds an agent runs its triggers (a cron, every so often, a
  moment, an event, or being asked): the gate first (a command that says whether there is work), then the
  charter when its session has not had it, the trigger's words, the events and what the gate printed, to its
  session, carried on, held, when it has ended, or started when it has none. A run is a record until that turn
  ends; one that fails is a line that notifies the user. `ask_user` puts a question as a card, and the answer goes
  back to the agent that asked under the question's id, kept for `get_answer`.

## Sound

The phone owns sound. What listens to him and what speaks to him are chosen on the phone and run by the
phone: a model on it, or a service it reaches itself with a key of his kept in its Keychain. His computer
sends words and receives words. It makes no speech, hears no recording and holds no key for either, and the
relay lends nothing.

| | Interface | Where | Providers |
|---|---|---|---|
| Outbound: text to audio | `Synth` (text in, PCM out a piece at a time), one file for each under `airband-radio/src/voices/` | `airband-radio/src/mouth.rs` makes the calls, on the phone | Any service that speaks OpenAI's `/audio/speech` (a row); services with a route of their own by the protocol's name (`generate-content`, `ssml`, `timed-stream`, `bidi`), every address and header from the row |
| Outbound, made on the phone | a file in `catalog/models/` | `airband-radio/src/models.rs`, run by its engine (`engines/ptts.rs`) | Phonon (Gradium, open weights, no key) |
| Inbound, on the phone | a file in `catalog/models/` | `airband-radio/src/models.rs`, run by the host's engines `phonon-coreml` and `cohere-nano-coreml` (`run_model`); on Windows by the core's own `engines/phonon_onnx.rs` (ONNX Runtime), from the same numbers, its row a `form_of` the phone's | Phonon 2.5 English (Fermion Research) or Cohere Transcribe 2 Nano (Cohere Labs, Apple devices only) |
| Inbound, live as he speaks | a dialect: a file under `airband-radio/src/ears/` and a line of `LISTENERS` | `airband-radio/src/ears.rs` | by the protocol's name (`usp`, `bidi`, `chunks`); which company speaks it is the row's to say |
| Inbound, a finished recording | `transcribe` (a WAV in, words out), a line of `UPLOADS` | `airband-radio/src/hears.rs` | Any service that speaks OpenAI's `/audio/transcriptions` (a row) |

A transmission is words (`Transmission.say`); the radio says them with the voice he chose (`voice.rs`,
`mouth.rs`) and tells the tower when they were heard. For listening the phone goes straight to the service: a
live one gives a short-lived pass for his key (`ears.rs` asks for it), and one that takes a finished recording
is sent the recording (`hears.rs`). The rule for when he has finished speaking (`Endpointer`) is in the core.
The names he is likely to say (his agents and their teams, from the roster the phone already has, and the
words of the trade the catalogue lists) go to a recogniser that can be told what to expect.

With nothing chosen for a job, nothing does it: he is told where to choose (Settings, under Listening or
Voice) at the moment he opens the microphone or turns reading aloud on, and nothing is used in its place. A
terminal radio (`airband radio`) prints what is said and takes a typed line; it makes no sound.

What he chooses is one mechanism in the phone's core (`airband-radio/src/choices.rs`). For each job (what
writes his summaries, what listens, what speaks) `Desk::choices(job)` is the one list: for listening and for the voice, a model on the phone or
a service with a key of his own; each with how it stands (ready, needs a key,
needs a download, being fetched, failed and why). `Desk::choose_for` picks one: a key is tested first and a model is fetched first. The test is the
phone's own: one request the provider's row names (`key.check`: a method, an address, how the key is
presented, and which statuses mean good, wrong key, or refused), chosen to cost nothing, read by its status
alone (`keys.rs`). A key that does not pass is not kept, and he is told which of those it was. One thing is chosen for a job at a time; that rule is in that file
and `ears.rs` and `mouth.rs` are handed the one thing to use. The choice is kept by the core
(`choices.json`); a key is kept by the host where its system keeps secrets (`DeskHost::secret`), goes only
to its service, and is never handed to a screen. A choice that stops working stays chosen and says why:
nothing else listens or speaks in its place. Summaries are written on his computer, so that list is the
computer's own (`GET reads`), with the one in use named by its id. The app draws one `ChoicePicker(job:)`
on the first run and in Settings alike.

The phone can also do both jobs itself, with a model on the device (`models.rs`). The program for it (its
`engine`, named by the model's row) is in the app and the model is not. An engine is either in the core
(`engines.rs`, one module each) or the host's own, which the host names in `device()` and runs when asked
through `run_model`; a model is listed only where its engine is and on a system its row allows. What is chosen
and loaded belongs to the desk (`Senses`), not to the process. The model is fetched late: he chooses it on the Voice or Listening page and only then is it fetched, once, from
`airband.dev/models/<name>/<version>/`, already in the form the phone runs, each file checked against its
hash. `scripts/host-model.sh` puts a model there. A row may also list files only some devices fetch
(`by_arch`): for the systems it names from the version it gives, the set made for the phone's chip (the host
says it, `HostDevice::arch`; the compiled sets are iOS builds, so a Mac never takes one), else the one for any chip; the listening model's Core AI form for iOS/macOS 27 is
that (an `.aimodelc` compiled ahead of time for each chip, else the portable `.aimodel`). A device's own copy of
the row (`models::for_device`) lists only what it fetches, so the download, its size and the checks go by that;
an older build reads past `by_arch` and fetches `files` alone. Gradium's Phonon runs in the core and stays
loaded while it is chosen. The two English voice models offer the same four voices. Phonon 31M (66 MB)
is under Apache 2.0. Phonon 13.3M (23 MB) is for noncommercial use under CC BY-NC 4.0. Each model's
row gives the page for its license (`with.license_url`). The link opens in the browser without choosing
or downloading the model. On iPhone and Mac the Listening picker starts with Phonon 2.5 English (345 MB,
iOS 18) and also offers Cohere Transcribe 2 Nano. Only the model he chooses is fetched. The app keeps the
last one used in memory and leaves both downloads on disk if he switches. Nano uses FluidAudio with speech
recognition alone, detects the language and splits long recordings at pauses. Both listening models run on
the Neural Engine
through the host (`run_model`): the core records, has the recording so far read again about twice a second
to show his words as he talks (each reading starts on all he has said by then, never queued behind another),
and has all of it read once more when he stops. `tools/phonon-live.sh` measures that on a Mac's Neural Engine
or GPU: the app's own listening file under the core's own listening, fed a recording as fast as it was spoken.
Getting Phonon ready the first time (Core ML compiling its encoders for the phone) takes up to 15
minutes, which its row says (`prepare_minutes`) and its card says before he picks it. Nothing waits for it: the
first run closes as the downloads start. While it is on its way and getting ready, `Desk::mic_readying` says
how far from facts alone (the download's bytes, then each encoder the host's engine says is done,
`model_steps`); a step with no measure of its own is shown as under way, never as filling. Meanwhile his backup,
when he chose one (a listening service whose key is on the phone, `Desk::choose_backup`), hears him and his
words go at once; with none the microphone stays shut (`DeskView::mic_opens`, which the app follows and
`Desk::talk` enforces). What the backup could not hear is kept, and heard by the model once it is ready
(`desk::hear_held_back`).

A call starts from when he joins: what was said before is in the chat and is not read out. The microphone never
opens by itself: a question is read to him and then waits in the chat (`airband-radio/src/call.rs`).

Every outside service, and every model that runs on a phone, is one small file in the catalogue: `catalog/providers/<id>.json`
and `catalog/models/<kind>.json` (beside them: one per coding tool, one per program the tower fetches to run a
model, and the words a recogniser should expect). Building `airband-core` puts them together into one
document that is compiled into the tower and the app (`crates/airband-core/src/catalog.rs`), so both know all
of it with no network. A newer copy is fetched from `airband.dev/catalog/` when he opens a chooser, and by
the tower twice a day (one piece of code for both, `airband_io::catalog`). So a new voice, model id or
price needs `scripts/publish-catalog.sh` and no new build.

A copy is taken only when all of these hold (`catalog::accept`):

- it is signed with airband's catalogue key, its `rev` is higher than the one in hand, and it has not run out
  (`expires`, 180 days from when it was published), so a copy replaced long ago cannot be served again;
- it is well formed (`catalog::check`): names are plain names, no provider is listed twice, a model's files
  stay inside its own folder;
- for every provider this build has compiled in, the interface it is reached through and everything that
  interface is told are unchanged, and so is the usual of every setting marked `reach` (an address, a
  region). A signed catalogue cannot send a key he has entered somewhere new, or have a known service called
  another way;
- nothing that starts a program on his computer is added or changed. Those offers (`command`,
  `on-this-computer`) are honoured only as compiled in, and the tower checks that again where the program is
  started (`tower/judge/models.rs`). The program fetched to run a local model (`catalog/servers/`) is always the
  compiled-in row;
- a version of a model this build knows keeps its files. New files are a new version, kept in a folder of
  its own (`models/<kind>/<version>`); the version already on the phone stays in use until the new one is
  whole.

Rows are read one at a time. One a build cannot read is left out and counted, the rest are kept, and the
tower's log says what was left out. A field a row gains later is passed over by a build from before it, so a new
field never costs an old build the row; the tests of the build that writes the rows refuse a field no row type
has, so a field written wrong is caught where it is written. The settings a row gives a program (`with`) are
read through one typed list of names per reader (`catalog::Key`: a tool's own `keys.rs`, the tower's
`judge/models.rs`, the phone's `models/field.rs`), and a test fails when a row says a name no reader reads.
What a coding tool's models are called (`model_names`, `not_models`) is at the top of its row, so a later copy
can name a new model without a new build. A provider or tool that is no more is listed in `retired` by its kind,
`{ "provider": "<id>" }` or `{ "tool": "<id>" }`; a build from before that split leaves such an entry out and
keeps the row as compiled in. `catalog/rev` holds the number and what the rows hashed to when it was
given: the tests fail when a row changed and the number did not (`scripts/catalog-stamp.sh` gives the next
one), and a copy with the same number and other rows is logged.

A way of calling a service is code and cannot arrive in a catalogue. A row names an interface and tells it
what it needs: `"by": { "interface": "<name>", "with": { … } }`. The code for each is in a table where the job
is done, looked up by that name: `READERS` in `tower/judge/models.rs`, `VOICES` in `airband-radio/src/voices.rs`,
`LISTENERS` in `airband-radio/src/ears.rs` and `UPLOADS` in `airband-radio/src/hears.rs`. Nothing else lists
interfaces. A program lists and calls only the offers it has the code for, so an old build reads a new
catalogue and shows what it can use. An offer can also say what its interface must be able to do (`needs`); a
build whose interface cannot leaves it out, where it would otherwise call the service the old way.

A provider's row says which jobs
the service does (reading, speaking, listening), through which interface, and what it has to be told, and what
to show where he chooses it: its maker and model, its price and the day that price was read, whether it is one
of the few shown first, and for a voice a few voices with their makers' sample clips. `airband
setup` and `airband model` are driven by the table for reading, the phone's pickers for listening and the
voice, and so are the calls. A
setting in use is `{"kind": <row id>, "offer": <offer id>, "key": …, <what differs from the offer>}`. A
provider can do one job more than one way (two voice models): each is an offer with an id of its own, and
the key is the provider's, asked for once. How a key is presented to a service on a common interface is in
the row too (`by.with.auth`: the header and what stands before the key). What can read on a tower is the
tower's to say: `GET reads` lists its own offers and which one reads now, by provider and offer.

The catalogue in use is one shared value (`catalog::current()`, an `Arc`), replaced when a newer signed
copy is taken; the tower and the app load and fetch it with the same code (`airband_io::catalog::load_kept`,
`refresh`). A later copy can add an offer to a provider a build knows only when it is reached
exactly as one of that provider's compiled-in offers is; any other is left out and logged.

The interfaces, and what adding one touches:

| Job | Interface (`by.interface`) | A new provider is | A new interface is |
|---|---|---|---|
| Reading | `chat`: OpenAI Chat Completions (`POST {url}/chat/completions`), which nearly every model service and local model server accepts | a row | a function and a line of `READERS` in `tower/judge/models.rs`; a tower release |
| Reading | `command`: a program on his computer, prompt on standard input, answer on standard output | a row with its arguments, compiled in | |
| Reading | `on-this-computer`: a model the tower fetches and runs itself | a row naming the model and the program that runs it, compiled in | |
| Speaking | `speech`: OpenAI's speech endpoint (`POST {url}/audio/speech`, raw PCM) | a row | a file under `airband-radio/src/voices/` and a line of `VOICES`; an app release |
| Speaking | `generate-content`, `ssml`, `timed-stream`, `bidi`: a wire protocol that is one service's own, named for the protocol, for what the common one lacks (word timings, SSML, a model reached only over a live stream). `bidi` is reached at the row's `stream` and told how to say the words (`style`). The row says where it is reached (`url`, which may name his settings in braces), how the key is presented (`auth`), what else is sent (`headers`) and the rate of the sound (`rate`) | a row | |
| Speaking or listening, on the phone | a file in `catalog/models/` | the row, with what its engine is told (`with`: rate, language, form, device, the system it needs, what to say while it is made ready), and the files under `airband.dev/models/<name>/<version>/` | a new engine: one module and one row of `HERE` in `airband-radio/src/engines.rs`, or one entry in the host's own table (`RadioModel.engines`), and an app release |
| Listening, a finished recording | `transcribe`: OpenAI's transcription endpoint (`POST {url}/audio/transcriptions`) | a row | a function and a line of `UPLOADS` in `airband-radio/src/hears.rs` |
| Listening, live as he speaks | `usp`, `bidi`, `chunks`: no common interface exists, so each is a dialect the phone speaks, named for its wire protocol. The row says where the stream is (`stream`), where its pass is asked for (`pass`) and how the key is presented (`auth`) | a row naming it | a file under `airband-radio/src/ears/` and a line of `LISTENERS`; an app release, because the phone talks to the service itself |

What the phone listens live with is one thing it makes for itself, `Pass { dialect, token, set, phrases }`
(`ears.rs`): `set` is whatever the service has to be told, so a service that needs a model or an address fits
without a new field. A live service gives a short-lived pass for his key; a service that only takes a
finished recording is sent it with the key. The phone's keys are kept by provider in its Keychain, so one key
serves a provider's voice and its listening.

## Reaching the tower

A phone paired through a relay sends every request sealed with the pairing's key. The tower's feed lists the
addresses it can be reached at without the relay (`direct`): its private network's (Tailscale, 100.64.0.0/10)
and, with `airband lan`, its local network's. The radio posts the same sealed request straight to
`/v1/sealed/<channel>` there (`link.rs` `straight`, `relay_link/sealed.rs`). When no address answers it uses the
relay. `airband lan off` takes the local network's addresses away.

What each address serves:

| Address | Serves |
|---|---|
| 127.0.0.1 | Every route, each opened by a token (the tower's own, or a radio's for `/v1/radio/`), and the sealed route |
| Private network (100.64.0.0/10) | The sealed route alone. Anything else, a request with a token included, is refused `not_allowed` |
| Local network (with `airband lan`) | The same as the private network |

## Several computers

Each computer runs its own tower and has its own pairing link. The app runs one radio per link and shows them
as one inbox, each message labelled with its computer's name (the tower's `station`, by default the short host
name). An answer goes back through the radio its question came from. On a call only one computer has the floor
at a time. Apart from his agents asking each other (below), towers do not talk to each other; the radio
carries what they need. It tells each tower which names the others use, and when each numbered agent there was
given its number (`POST taken`), so no two agents on his screen are called the same, and an agent's number,
given once, does not move when another agent appears. It sends the agents of his other computers with what he says
(`others`), so a tower can answer that his words are for one of those (`elsewhere`).

Agents on one of his computers can ask agents on another (`airband.peer/1`, docs/protocols.md), an
experimental feature off until he turns it on (Settings, under Experimental, or `airband peers on`). His phone
introduces the towers, as it is the one place both are paired: it makes a secret for the two alone and gives it to
each over the sealed channel it already has (`POST /v1/radio/peer`). Each tower pulls the channel toward itself
at the relay, sealed with keys of that secret alone, and calls the other's as a radio calls its tower; the relay
is unchanged and sees what it sees of a radio. What a peer key opens goes to `tower/peers/inbound.rs`, which
answers A2A's methods and the agents' cards and refuses every other path, so a peer can never answer a card,
change a setting, start, take over or switch anything, with one exception he opts into per computer: giving
a session away (his phone's switch under Experimental, or `airband peers move on`; off on every install). Then another computer may pull one of its
agents that is between turns, and it is ended there only once that computer has its files in place and can
carry it on, held, under the same id (`airband move`, `tower/peers/moving/`). What a session is, and where its
files go, is each tool's adapter's (`Harness::moves`); the work in its folder goes through git, never touching
his branch, index or files, and lands in his copy only as a fast-forward of a clean one, else in a new worktree. An agent sends with `airband send <computer>/<agent>` or
`airband mcp`; the message is delivered framed as another agent's, and its answer comes back as a task's end.
The tower keeps the hop limit, per-pair limits and his off switch (`airband peers off`) from its own records. A
team with no agent running gets one started at once, as any agent can start subagents of its own, and his chat
says so.
The tower puts `airband mcp` in each coding tool's own settings (`adapters/mcp_servers.rs`, by the shape each
tool's row gives) whether or not the feature is on; the server lists the tools that ask other computers only
while it is on, so agents know they can ask.

## Pictures

The tower copies only a picture an agent sent him (`picture` with `shown`), or one named in what it wrote that
lies in its own folder or a temporary one. One the agent only looked at is never opened. A picture he pastes
into Claude Code comes through with his typed message. The tower (`tower/pictures.rs`) keeps a small JPEG copy
in `~/.airband/pictures` for 30 days and attaches up to four to a message. The radio core fetches a copy when
the screen needs it (`Radio.picture`), in parts, and keeps the file for 14 days.

An agent sends him files on purpose with `send_to_user` (`airband mcp`, in every coding tool), or, over the Agent
Client Protocol, with `image`, `resource_link` and `resource` blocks in what it says (`acp.rs`). Both reach
`POST /v1/agent/share` (`tower/sent.rs`), which refuses anything where his keys live (dotfiles, hidden folders of
his home, `~/Library`, `~/AppData`, airband's own folder) and keeps the rest: a picture as above, a video or any
other file copied into the attachments folder (`tower/attachments.rs`). They go with the agent's next message or
question, at once with a caption, or alone after a minute of silence. The phone fetches a file only when he opens
it (`GET file/{id}`, in parts, sealed like everything else).

## Who is who

An agent is known by its id, which does not change while it runs. Its callsign can change when he names the
session, and a later agent can be given a callsign an earlier one had. So every log line records the id of the
agent that said it, and a client gets both (`agent` and `from` on a message, `id` and `callsign` in the roster).

A radio follows the chat by change count (`since`), not by position: a line it already has comes again when its
short version is made or its sender is renamed.

## The feed, and what is in it

A host draws `Desk.view()`: one feed of reports, questions and what he said, oldest first; his teams, each in the
state of whichever of its agents most needs him; whether a poke would do anything; and the quick messages to
offer. All of it is worked out in the core, so every host shows the same thing.

- Summaries. The news comes first and the question last. What the work left outside the conversation is
  always kept with its number: a commit, a pull request, a build, a deploy (the prompt in `judge.rs`).
- Masking. Keys and tokens in what is said are replaced by their prefix and dots before the chat keeps, sends
  or summarises it (`redact.rs`). What an agent is given is not touched.
- Open questions. A question stays open until he answers, he dismisses it (`POST dismiss`), the agent speaks
  past it three times, or six hours pass (`tower/entries.rs` `open_ids`).
- Notes on the way. For an agent at work for four minutes without a word, the labels of its steps go to the
  model, which writes one line if he would look for something in them (`progress_loop`, `judge::progress`). No
  notification, not read aloud.
- Stalled and Poke. The judge can find that an agent said what it would do next and stopped. `Desk.poke`
  sends "Keep going." to every such agent.
- Quick messages are data the tower serves (`quick_defaults` in `radio.rs`, and `quick` in its configuration).
- Subagents are counted from what an adapter reports. What each team is doing comes with the roster
  (`DeskRoom.doing`, and per agent in `DeskRoom.members`), never in the feed.
- Permission. A harness's permission prompt arrives as a question with Allow and Deny (`tower/permit/`).
  The buttons send `airband_core::radio::ALLOW` and `DENY`. Words of his own said in reply to the request are
  read by a model (`judge::consent`), and only a plain yes allows it. A "yes" not said in reply answers none.
  The tower never answers one itself. An agent's question through its harness's own asking tool comes the same
  way, with the answers it offered as buttons. Several in one prompt are put one at a time, each with its own
  buttons, and his answers go back together in the shape the tool takes. The putting is shared
  (`adapters::ask_each`, `ask_each_while`, `leave::asking`); an adapter only reads its tool's questions (a hook's
  `Permission::questions`, a watcher's server requests) and writes his answers back, and the ACP client fills
  an agent's forms (`elicitation/create`) the same way. The tower and the radio see only single questions.

## Notifications

What deserves a notification is the tower's decision (`tower/push/`): a question, a report, a message no model read (`unjudged`), a permission card,
when the phone is neither on a call nor showing the chat, and only while the line is news. The tower seals it and
the relay hands it to the push service, so neither can read it. One line, one notification, in the chat's words,
kept under the line's tag. Once shown it stays in his notification history: when the line stops being news (its
place in the reading queue ends for any reason, the one change `Inner::set_aloud`) nothing is sent to the phone,
and the tower only stops counting it as shown (`push::forget_ended`). When fewer agents wait on him, a phone is
sent the new count alone for its icon badge, quiet: to the app in the background, never shown. Opened from a notification, the app
shows the line at once in the notification's words and asks that computer for its chat afresh; the chat's own line
takes its place when the chat reaches the line's change count, and a computer that is not answering is said to be
(`Desk::open_message`, `DeskView::opening`). Each push also asks iOS to give the app a moment behind the lock
screen (`content-available`), in which it fetches every computer's chat (`Desk::catch_up`); iOS may not, so nothing
depends on it. On the iPhone a notification extension (`apps/apple/Notify`) opens it with the
radio core. An answer given there is sent in the background (`Desk.answer_now`), or kept and sent later. The app
and the extension share a folder (the App Group `group.dev.airband`) for what both keep that is no secret, through
the core (`airband-radio/src/shared.rs`): each team's colour, and the sets of a question's answer buttons, newest
first, the newest 32 kept. A change to them is kept under a lock on a file there, let go before iOS is asked;
each registers the whole of what is kept, and once iOS has it, registers again if the number of the last change
has moved on since, so neither leaves the other's out. Pairing links and keys stay in the Keychain.

## Accounts

Someone with several subscriptions can see how much of each is used and move every running session on a computer
to another one, from the Accounts page or with `airband accounts`. A switch takes a tap on the account and
cannot be said. `tower/accounts.rs` keeps the list for five minutes and looks at saved logins every three hours
so none lapses.

Every tool's accounts are kept the way its row's `logins` says (`adapters/logins.rs`). For a tool kept by its account
service (`logins.oauth`, `adapters/logins/oauth/`; Claude Code's row is one): saved logins are keychain items of airband's own, and a switch
swaps the one Claude Code reads; running sessions pick it up within 30 seconds. On Linux and Windows Claude Code keeps its login in a file
(`.credentials.json`), which a switch swaps the same way, with saved logins sealed in one file in airband's
folder; where Claude Code on Windows keeps it in the system's credential store, a switch is refused. A login's
refresh token changes each time it is used, so airband has to be the only keeper of saved logins on a computer.

Claude Code can leave the account name behind when a login ends. The first list in Settings keeps saved
accounts selectable while the tower checks which login is in use. A login marked ended with both tokens
cleared lets him choose another saved account or sign in again with `airband accounts add` and choose the
same one. When a login could still be in use and the tower cannot tell whose it is, the tower leaves it
alone and refreshes no saved login.

## The homepage

`site/index.html` is the whole of airband.dev: one static page (`AirbandSite` in `infra/cdk.mjs`), deployed by
its own workflow. It sends iPhone and iPad users to the app's public TestFlight link, and Mac users to the App
Store. Its form posts an email address to the relay, for someone who wants to be told when airband launches; the
relay keeps each address with the time, and sends nothing.
Charles chooses who of them gets an invite on the admin page the relay serves (relay.airband.dev/admin, which
airband.dev/admin points to; `admin.rs`): it lists every request and sends the ones he picks, through App Store
Connect, to the app's external TestFlight group, so Apple emails the invite (`testflight.rs`). Only one address
can sign in, with its password; both live in AWS Secrets Manager (`scripts/admin-password.sh`), and a sign-in is
a cookie whose token the relay keeps only as a hash.

## What is kept

`~/.airband/airband.db` (SQLite) holds the chat log, every agent event as it arrived (credentials masked), a
receipt for every utterance the tower has taken, every attempt to deliver his words, and the engine's memory,
events, allows, triggers and runs, and the questions agents put to him on purpose (`tower/engine`,
`tower/schedules`). An utterance has a
receipt before it is routed, and an event is recorded before it is acted on, which makes a retry safe across a
restart. Events, receipts, deliveries, runs and questions go after a month; the newest 5,000 messages stay.

Everything the tower keeps says its version. The database says it as `pragma user_version` (1; a file with
none is from before versions and is stamped); a newer build's database is not opened, and the tower does not
start on it and says why. `config.json` says `"schema": "airband.kept.config/1"`, is written only by a change
(reading it writes nothing, except to make it, to fix a token reading would make up, or to take a secret out
of the clear), keeps every setting this build does not know, and a newer build's is not read or written. The
kept keys, `accounts.json`, saved logins and a reader's notes on a transcript carry `schema` the same way
(`airband.kept.keys/1`, `airband.kept.claude-code.accounts/1`, `airband.kept.claude-code.saved-login/1`,
`airband.kept.claude-code.reader-note/1`). What the tower says to a holder, and what it answers, says
`airband.hold/1`; a holder outlives the tower, and a line with no version is from before versions.

Whether he has heard a message is kept on the message (`aloud`), not in a second list, and changes through one
function that logs each change with its reason (`Inner::set_aloud`). Whether a radio is there is one record
per radio, which is what the radio itself last said (on a call or not, showing the chat or not, with every
request), read by one clock (`Presence`, `THERE`). Something he says is answered at once with "taken" and its
outcome arrives in the feed, so no request waits on a model. On the phone, every failed request ends in one named cause
(`LinkError`), and the trail of them stays on the phone. No log, trail or diagnostic is uploaded anywhere; the
relay logs only its own failed calls, with no content and six characters of the channel. `docs/protocols.md`,
"What is written down, and where it stays".

Every JSON file of ours (the phone's, the shared folder's, the tower's and the relay's) is kept in one envelope,
`{"schema": "airband.kept.<file>/<n>", …}` (`airband_io::kept`, on `airband_core::schema::Speaks`). A file with
no `schema` is from before versions and reads as version 0, today's shape; one a newer build kept is left
exactly as it is and never written over, and what the older build does instead is said where it is read. On the
phone, his unsent words are in `outbox.json`, in types of the phone's own, apart from the chat in `radio.json`,
so a line of chat the build cannot read never sets them aside. The catalogue document says its shape
(`schema`, `catalog::SPEAKS`) apart from `rev`, which counts what is in it; the pairing link says its version too.

## Compatibility

His phone, his computers, a holder and the notification extension are updated at different times, so each
reads what an older one says and keeps, and refuses what a newer one says only with a typed reason that says
which side to update. Everything said between long-lived processes and everything kept on disk says its
version (`airband_core::schema`); a build reads a range of them and answers each in its own shape. A radio
speaks to each tower the newest version both read; with none in common the phone shows "update the app" or
"update airband on <computer>" from the type. A kept file with no version is from before versions and is
read; one a newer build kept is never written over. A release of the tower must read every version a live
app build speaks (`apps/apple/live-builds.json`, checked by the core's tests and the Release workflow). The
rules, and what each version added: `docs/protocols.md`, "Compatibility". The published catalogue is checked
against the one compiled into the build being released (`scripts/publish-catalog.sh`).

## Names

The tower is the daemon on your computer. A radio is a client. An agent is anything that does work on your
behalf and reports when it stops; the code also calls one a session. A room is one project: every agent working
in it, on any of his computers, by the project's team key (its git remote, else its folder under his home;
`routing::TeamKey`). Rooms and callsigns make themselves from where agents run and what he named their sessions;
what he renames or moves is kept on the phone and told to every computer (`POST teams`).

## For contributors

- A rule goes in `airband-core` if it needs no I/O, and gets a test there.
- A host that finds itself deciding something has found a missing function in the radio core.
- The tower has no `if harness == …` anywhere, and starts no tool's watcher by name: it starts every adapter's (`adapters::watch_all`). Keep it that way.
- Messages from agents are untrusted input to the model that judges them. That model is given no tools.
- CI runs on every push to main that changes code: build and tests on Linux, Windows and macOS, the radio core
  for Android, the iPhone app and its Swift tests, and every end-to-end suite that needs no model (on Linux,
  and the Windows one on Windows). The suites, and what each needs (a
  model, Claude Code, a simulator, a Gemini key, Windows), are listed once, in `tools/suites.py`: CI and
  `scripts/check.sh --full` both run from it, each what it can. Run `--full` before a release.
- A suite is built from `tools/harness.py` (its checks, throwaway homes, a tower and a relay of the build) and
  reads the protocols' names from the build (`airband wire`). It asserts on typed data (`/v1/status`, the feed, a
  reply's `effect`), never on the tower's log or on the words it says.
- Say what was run and what was only compiled. `docs/state.md` is the record; keep it true.
