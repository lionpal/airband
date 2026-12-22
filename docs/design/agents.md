# Design: agents that keep going

Status: built, and always on wherever the tower runs: there is no switch, and nothing runs until the user allows
it. Tested by the tower's tests
(`tower/engine/tests.rs`) and `tools/e2e-engine.py`.

The user wants to hand airband a responsibility by voice ("make sure research finds every copy of our customers'
stores first, then as many others as it can, and reports when asked; check on it every couple of hours"), and then hear back only when they are needed. Something has to hold the agents
doing the work to it, correct them, and stand in for the user on calls the user would otherwise make, such as
whether an email should go out. It has to keep doing this when a computer is off.

The rule: **airband does not model the work.** There is no goal schema, no measures and no workflow steps. A
model reads plain words and decides. airband gives it five small things.

## 1. An agent is one file in memory

`agents/<name>.md` in the memory folder: settings in TOML between `+++` lines, then the charter in the user's
words: what it is responsible for, what it may decide for the user, what it must ask about, whom it oversees.

```
+++
name = "shops lead"
folder = "shops"          # a team, a folder, or nothing for the memory folder itself
home = "mini"                     # the computer it runs on; with none, where the file was written
also = ["laptop"]                 # those that take it over, in order, while home is away
harness = "claude-code"           # its coding tool (the usual)
session = "keep"                  # keep (one session of its own), fresh (a new one each run), or an agent's name
reports_to = "owner"              # optional: another agent in memory, which gets what this one would tell the user
manages = true                    # optional: says it leads a team (every agent may make its own workers with set_worker)
may = ["approve replies to merchants"]            # its card: what it decides on its own,
asks = ["anything that costs money"]              # what it brings to the user first,
never = ["promises a date", { says = "sends email itself", deny = ["mcp__gmail"] }]   # and what it never does

[settings]                        # the coding tool's own settings for a session started for it
model = "sonnet"

[[when]]
every = 120                       # or cron = "0 9 * * 1-5", at = "2026-12-08 09:00", on = "shops.new-list"
gate = "scripts/anything-new.sh"  # optional: exit 0 wakes it with what it printed, 1 means nothing to do
prompt = "Check on research and replies."

[[when]]
on = "shops.*"
+++
You make sure the shops agents do their work. Research comes first: ...
Replies to merchants: approve them yourself when ...; ask the user when ...
```

Agents write these files with their own file tools when the user asks ("watch research, and every couple of
hours..."): the agent the user is talking to drafts the file. Nothing in a new or changed version runs until the
user allows that version on a card on their phone, by its home computer. The card shows the whole file. A lead
is just an agent whose charter says it oversees others. There can be several.

### New agent: Agent Builder

New agent on the Agents page (Apple and Android) starts Agent Builder: a new session of the user's own coding
tool, in the memory folder, told how to help them hand off one piece of ongoing work (`tower/engine/builder.md`).
It is told their projects (the folders their tools worked in, newest first) and the agents they already
have, and opens by asking what to take off their hands, with a few choices across their projects and the rest
of what their tools reach (email, calendar, an account they run), unless what they said or the chat makes it
clear. Not every agent is for a project: one works in a project's folder only when its job is in those files;
any other works in its own memory folder. The memory folder Agent Builder runs in is never taken for what an
agent is for.
Under its Start button one line says what it is, "A new session of Claude Code on Mac mini · Opus · Bypass",
since it is a new session of their tool with its permissions; Change there shows the computer, the tool and its
settings to pick, and the default is their usual for each. The phone opens its chat when it starts. It looks
before asking, proposes two or three things from what their tools can reach, asks at most three questions,
checks read-only that the job can work (a connector in a tool's settings is only a hint), and writes the
agent's file for the usual Allow card. The settings it ran with give the new agent nothing: its card does.
Agent Builder becomes the agent it makes. It writes the file with its own chat as the session; once the user
allows it, the chat takes the agent's name and the agent runs there, with the whole conversation that made it.
An agent whose work is in a project's folder carries the conversation on in a new session there (the tower's
record of it, given with the first message, so any coding tool can), which joins that folder's team, and the
builder's chat is archived. One agent per chat: for a team it becomes the lead, which makes its workers.
Agent Builder keeps nothing of its own: what it learns of a project goes into that agent's file and memory
folder, so one builder can serve several projects. Agents are not offered in the user's other chats unprompted.

Create agent in a chat's menu (under Stop, or first when there is nothing to stop) starts Agent Builder on that
chat's computer with the latest part of that conversation. It suggests one to three agents only from what the
chat shows the user repeating or asking for, and what their tools can reach; when nothing there repeats, it says
so and asks. That menu no longer has Move to or Pin: the agents list does both.

### Kept on by the agent you are talking to

Most ongoing work starts in a conversation: "check the checkout issue again tomorrow." The agent offers, in one
line, to keep doing it itself ("I can check it each morning until it's fixed. Want that?"); on a yes it writes
the file with `session` naming itself, so the work stays with the agent the user already knows, and the user
allows it with one tap. When the job is done (the issue is fixed), the agent ends it with `finish` and says why:
its file is set aside under `finished/` in memory, and the user reads one line, "checkout is done: the fix
shipped."

### Its picture

The user can give an agent a picture on its card: the phone makes it a square picture (up to 256 pixels a side), using PNG for transparency and JPEG for opaque pictures and the
tower keeps either encoding at the existing sync path `avatar.jpg` in the folder named for the agent in memory, so it reaches every computer with the
rest of memory. The agent list carries its version (`avatar`); apps fetch it once per version and show it
wherever the agent's initials would be, on every session the agent runs in (`defined_as`). It changes only how
the agent looks, so there is no card for it.

### Its card: may, asks, never

`may`, `asks` and `never` are the agent's card, a few words a line: what it decides on its own, what it brings
to the user first, what it never does. The Allow card shows them above the file, and the app shows them on the
agent's card. A `never` in words alone is the agent's word. A `never` that names tools (`deny`, in the coding
tool's own permission names: `mcp__gmail`, `Bash(git push:*)`, `Write`) is kept by airband: each session started
or carried on for the agent is kept from those tools by its tool's own deny rules, whatever its permission mode,
bypass included. A coding tool's row says how (`with_deny`; Claude Code takes `--settings` with
`permissions.deny`); where it cannot, every `never` is only the agent's word, and the card says so (`kept`). A
changed `never` takes effect the next time the agent's session is started or carried on. An agent that runs in a
session the user started themselves (`session` naming it) is kept from nothing.

## 2. Triggers: a time, an event, or being asked

Each `[[when]]` gives the agent a prompt at a time (`cron` in local time, `every` so many minutes after the last
run ended, once `at` a moment) or when an event comes (`on` a topic, `.*` for all under it). Every agent also
runs when asked (`run_agent`, `airband engine run`). A gate can skip a run that has nothing to do without a
model. A run is told the charter (when its session has not had it, or it changed), the trigger's prompt, the
events it waited on and what its gate printed. What it then does is its own decision.

A run is a record from when it fires to the end of the turn it started. The missed-run rule holds: a cron missed
while the computer slept by longer than a run may take is skipped and written down. An agent mid-turn is waited
for up to 30 minutes. One whose session ended is carried on, held, with its whole conversation.

If a handoff has replaced the session and the previous one has gone, the tower closes the old
run before checking what is due. If the same session lost both its process and its connection,
the tower can release the failed turn once there are no open calls, helpers, stops, questions
or deliveries to settle. The next scheduled turn opens the saved session. The tower keeps
the interrupted run in its history and never repeats its prompt automatically.

The tower records the holder's process at startup, before the tool can report its own.
For a named agent that keeps its session, it follows the scheduled turn even after the run
times out. After an hour without progress it checks again a minute later. If the same
holder still owns the turn, no call or helper is active and no message, question or stop
needs attention, the tower asks that holder to end once. It checks the process on the
connection that receives the request. A slow connection alone cannot authorize a restart.

After a confirmed loss, the next scheduled delivery includes the charter and a reminder to
check local history, files and jobs for unfinished work. If Claude Code specifically reports
that the requested conversation is missing before running a turn, the tower can start fresh
under the same Airband identity with the conversation Airband recorded. This needs no
summary from the failed process. A sign-in error or usage limit cannot authorize this fallback.

A cron waiting for a busy agent uses the latest approved charter and prompt when the agent becomes free.
Editing those words keeps the same tick and run history. A proposed or refused edit leaves the approved
words in effect. A paused or removed trigger cannot wake the agent, and a waiting turn cannot move to a
different session.

## 3. Events: a light bus across every computer

An event is a topic and words. The tower publishes `run.done` (with what the agent said), and
`agent.allowed`. Stopping a run skips it. Failures stay in local history as `run.failed`. Only a worker’s lead
gets an alert through `needs.<lead>`. Agents publish with `publish_event`, and scripts with `airband engine event <topic>
<words>`. Every computer with the engine on gets each shared event and keeps it three days, so one that was away
catches up. A worker exchanges agent-authored events with its direct lead and its own workers. Reports and requests for help go to its lead. These checks also apply to wildcard subscriptions. Paired towers that understand these checks exchange agent-authored events directly. A tower from before the checks can still exchange script and system events. An event never wakes the agent that caused it. Events that arrive while an agent's run is open wait
for the next run, which gets them all.

## 4. Memory, on every computer

Memory is the folder `~/.airband/memory`: the agents' files, and a folder for each agent with what it needs to
carry on (notes, decisions, promises, lessons, and the scripts and lists its work uses). Every computer with the
engine on keeps a full copy, so any computer that may run an agent, and any session that takes over from one,
has it. Any file is copied, text as its words and anything else (a picture) as its bytes, up to 1 MB a file and 10 MB for each folder at the top; never one whose name
says it holds secrets (keys, certificates, `.env`, credentials) or a hidden one. A file that is not copied (one
too big, or one past its folder's budget) is never taken as removed: it stays where it is, `airband
engine` lists it with why, and the agent whose folder it is is told on each run until it is dealt with.

An agent defined in memory is told, with its charter, that this is its memory: what it keeps only in its coding
tool's own memory stays on one computer and one tool. Sessions that are not agents defined in memory are told
nothing of it, and nothing of theirs is copied: most are started for one job and ended.

Each change is a version, and the newest version of a file (by time, then computer) wins everywhere, a removed file included.
`recall` searches it (SQLite full-text search, best passages first) along with the newest events.

Memory belongs to the agents defined in it, and there is no permission system. An agent keeps its own memory in
`<name>/` (or the folder its charter names), rewriting rather than appending, and its charter can ask for compaction ("keep brief.md under 500
words"). Every other agent, a worker included, reads memory but does not write it. A worker is an ordinary
session that does what it is given, on whatever tool and model suits the work. It reports in its answer or with
an event, and the agent that oversees it decides what is remembered. So a worker's runs tell it to read memory
but not write it, and name its lead as the one that keeps what it learned; a lead's runs tell it to keep its memory
easy to pick up: a short brief saying what matters now and where the rest is, and a file for each subject.

### Never a secret

Memory goes to every computer and, when the user turns it on, to a git remote, so it never carries a secret. A
file is left out, wherever it is written, when its name says it holds one (keys, certificates, `.env`,
credentials) or when what is in it looks like one: a credential of a shape its issuer fixes (the catalogue's
secret shapes, as the chat's redaction knows them) or a value set for a name that says it is a secret
(`password = ...`, `API_KEY: ...`, `Authorization: Bearer ...`) that is long enough to be real and is not a
placeholder. A file left out is listed with why, and its agent is told on each run. Agents are told to keep only
where a secret is found (a keychain item, a vault entry, an environment variable's name), never the secret.

### Backed up to git

Off unless the user names a remote: `airband engine git <remote>` (`airband engine git off` stops it). Memory
goes as one repo, for all agents at once, from that computer, a few minutes after it changes: built afresh each
time beside memory (never the memory folder itself) from exactly what memory holds, so nothing memory leaves out
is ever pushed, and each file is checked for a secret again before it goes. One commit when anything changed, on
top of what the remote has; none when nothing did. git runs with the user's own sign-in and never stops to ask
for one; a remote it cannot reach is said once in the chat. Turn it on for one computer.

## Any coding tool

Nothing here belongs to one tool. An agent's file names its tool (`harness`: Claude Code, Codex, Gemini, any tool
airband has an adapter and a launcher for) and that tool's own settings. A run reaches it the way airband reaches
any agent: as plain words, delivered by its adapter. The tools an agent uses (`engine`, `publish_event`,
`recall`, `ask_user`) are MCP tools, which every such tool loads. A lead on one tool can oversee workers on
others.

## 5. A home, and taking over

The computer that holds an agent runs its triggers. That is its home, or, while home is away, the first
computer after it in `also` that is there. The holder renews a lease every minute through the sync. A computer
takes an agent over when the lease has lapsed and no computer before it in the list has been heard from for
three minutes. When an earlier computer is back, the holder gives the agent back between runs. A new holder
starts the agent's session afresh from its charter and memory. This works for agents whose work is memory and
messages (a lead). An agent whose work is one computer's folder, browser or mailbox should have no `also`.

## Standing in for the user

The user's judgment is written once, in words, in a lead's charter: what a good reply is, when no email is
needed, when to ask. The lead decides, and asks the user (`ask_user`, a card) only when its charter says to or it
is unsure. Its runs and events are the record of what it decided.

A worker's file says whom it works for: `reports_to = "<lead>"`. The tower then routes what the worker would
tell the user, whatever its tool, since every line an agent says passes through the tower:
- something only the user could act on (the tower reads each line for that, as it does for any agent) runs the
  lead at once, on `needs.<lead>`; so does the worker's `ask_user`, which the worker is told went to its lead;
- its other reports wait for the lead's next run, whatever runs it (`reports.<lead>`);
- its chatter goes nowhere.

Every agent defined in memory can run its own team. With `set_worker` it makes, changes and retires the agents
that report to it, on whatever coding tool and model each job needs, and what it writes runs without a card: the
user's Allow of the root agent above them (the one that reports to nobody) is the approval, given once. Its
workers can do the same for theirs. The tower knows which agent asks, so a file written into memory any other way
waits for the user as always. An agent cannot change its own file or take over an agent that reports to another or
to nobody, so making or changing a root agent always waits for the user. Each change is a quiet line in the
user's chat, saying how many lines changed (opened, which), and an `agent.allowed` event, and the user can refuse or remove any of them.

The worker's lines stay in the user's chat, quietly: they wake no phone and are not read out on a call, and the
roster tells a radio whom each reports to, so it can show workers under their lead. Three things stay the
user's: a request for leave to do something on their computer, a notice that the agent needs them at its
keyboard, and the answer to anything the user wrote to the worker themselves. The lead's own messages reach the
user as any agent's do. Every agent has the two implicit triggers, so any agent can be a lead, and a lead can
report to another.

The engine owns the session each agent runs in. It starts one in the user's defaults for new agents (and the
settings in the agent's file), named for the agent, and carries the same session on once it has ended, with the
same settings. A file that names a session (`session = "<callsign>"`) runs in exactly that one, or that one
carried on: never another session the agent ran in before. A session the user ends is ended; the next trigger
carries it on, or starts one, from the agent's file and its memory.

Agents reach each other by the names in their files: `send_to_agent` to `watchdog` reaches the session the agent
`watchdog` runs in on that computer, whatever the session is called, before any callsign or team of that name.
So a worker reaches its lead, and the lead its workers, by the names the user gave them, even after a lead is
renamed and starts a new session. On another computer, name the computer too (`mini/watchdog`).

For agent-to-agent messages, a worker can talk to its direct parent and to its own direct workers.
Naming a session, using its callsign or addressing a team does not grant access to a worker. The same
rule applies to a prompt sent with `run_agent`. Workers of the same parent go through that parent.

Fixed, whatever a charter says:
- only the user's Allow on a card lets a version of an agent's file run, and a changed file waits for it again:
  meanwhile, and after a Deny, the version allowed last runs as it was, so a change waiting stops nothing;
- another agent's words are the user's approval only where the user's own charter for that agent says so; and
- the user can stop any agent: Pause on its card (`paused = true` in its file), or all at once from the Agents page.

## Wire

- `GET /v1/agent/engine`, `POST /v1/agent/engine/run`, `POST /v1/agent/event`, `POST /v1/agent/recall`;
  questions: `POST /v1/agent/ask`, `GET /v1/agent/ask/{id}`.
- Between computers: `POST /v1/peer/sync`, on each pair's sealed channel. It works only while messages between
  computers are on, the same switch agents use to ask each other.
- MCP tools, listed only while the engine is on: `engine`, `run_agent`, `set_worker`, `publish_event`, `recall`,
  `ask_user`, `get_answer`, `finish`. `POST /v1/agent/engine/worker` is `set_worker`; `POST /v1/agent/engine/finish` is `finish`.

## Not yet

- Budgets: a hard cap on what an agent, or a lead and its workers together, may spend in tokens.
- A `never` kept by coding tools other than Claude Code (their rows say no `with_deny` yet).
- Semantic search beside full-text search.
