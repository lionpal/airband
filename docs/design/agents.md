# Design: agents that keep going

Status: built, experimental. Off until the user turns it on: `airband engine on`. Tested by the tower's tests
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

[settings]                        # the coding tool's own settings for a session started for it
model = "sonnet"

[[when]]
every = 120                       # or cron = "0 9 * * 1-5", at = "2026-12-08 09:00", on = "run.failed"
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

## 2. Triggers: a time, an event, or being asked

Each `[[when]]` gives the agent a prompt at a time (`cron` in local time, `every` so many minutes after the last
run ended, once `at` a moment) or when an event comes (`on` a topic, `.*` for all under it). Every agent also
runs when asked (`run_agent`, `airband engine run`). A gate can skip a run that has nothing to do without a
model. A run is told the charter (when its session has not had it, or it changed), the trigger's prompt, the
events it waited on and what its gate printed. What it then does is its own decision.

A run is a record from when it fires to the end of the turn it started. The missed-run rule holds: a cron missed
while the computer slept by longer than a run may take is skipped and written down. An agent mid-turn is waited
for up to 30 minutes. One whose session ended is carried on, held, with its whole conversation.

## 3. Events: a light bus across every computer

An event is a topic and words. The tower publishes `run.done` (with what the agent said), `run.failed` (with
why) and `agent.allowed`. Agents publish with `publish_event`, and scripts with `airband engine event <topic>
<words>`. Every computer with the engine on gets every event and keeps it three days, so one that was away
catches up. An event never wakes the agent that caused it. Events that arrive while an agent's run is open wait
for the next run, which gets them all.

## 4. Memory, on every computer

Memory is the markdown in `~/.airband/memory`. Every computer with the engine on keeps a full copy. Each change
is a version, and the newest version of a file (by time, then computer) wins everywhere, a removed file included.
`recall` searches it (SQLite full-text search, best passages first) along with the newest events.

Memory belongs to the agents defined in it, and there is no permission system. An agent keeps its own memory in
`<name>/`, rewriting rather than appending, and its charter can ask for compaction ("keep brief.md under 500
words"). Every other agent, a worker included, reads memory but does not write it. A worker is an ordinary
session that does what it is given, on whatever tool and model suits the work. It reports in its answer or with
an event, and the agent that oversees it decides what is remembered.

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
needed, when to ask. A worker's charter can say that its replies go to the lead. The lead decides, and asks the
user (`ask_user`, a card) only when its charter says to or it is unsure. Its runs and events are the record of
what it decided. Fixed, whatever a charter says:
- only the user's Allow on a card lets a version of an agent's file run, and a changed file waits for it again;
- another agent's words are the user's approval only where the user's own charter for that agent says so; and
- the user can stop it all: `airband engine off`, or `paused = true` in a file.

## Wire

- `GET /v1/agent/engine`, `POST /v1/agent/engine/run`, `POST /v1/agent/event`, `POST /v1/agent/recall`;
  questions: `POST /v1/agent/ask`, `GET /v1/agent/ask/{id}`.
- Between computers: `POST /v1/peer/sync`, on each pair's sealed channel. It works only while messages between
  computers are on, the same switch agents use to ask each other.
- MCP tools, listed only while the engine is on: `engine`, `run_agent`, `publish_event`, `recall`, `ask_user`,
  `get_answer`.

## Not yet

- Budgets: a hard cap on what an agent may spend in tokens.
- Showing agents and their runs in the app. For now they show in the chat (cards, run lines, failures) and in
  `airband engine`.
- Semantic search beside full-text search.
