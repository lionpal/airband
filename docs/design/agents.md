# Design: agents that keep going (goals, memory, and a coordinator)

Status: proposed. Of what is here, only schedules and questions are built ([schedules.md](schedules.md)).

The user wants to say two kinds of thing to airband, and have them happen without spending tokens for nothing:

- **A goal.** "Get another 50,000 stores into the index." Something has to plan the work, use the agents
  that already exist or start new ones, notice when one stalls, and say when it is done.
- **A question about everything.** "How are my projects going?" Something has to know what each project is
  doing without reading every conversation, offer to keep an eye on one, and then actually do that.

Both come down to the same need: **memory that lasts, stays small, and lives where the work is.**

## 1. One primitive: the agent

There is no special coordinator. Every agent is a session of some coding tool, reached through airband's
adapters. What differs between agents is four settings, and airband offers all four to any agent:

| Setting | What it is | A project agent | The airband-wide agent |
|---|---|---|---|
| **Scope** | what it can see | its folder and its own conversation | every project's brief, every agent on every computer |
| **Standing** | how long it lasts | a session, which ends when its terminal closes | an identity with a ledger (§3), restarted anywhere |
| **Authority** | what it may do without asking | what its coding tool allows in its folder | a written policy (§6), enforced by the tower |
| **Triggers** | what wakes it | the user typing | the user, its schedules, its goals' events |

A coordinator is then one agent configured with wide scope, lasting standing, authority to watch and nudge,
and triggers from its goals. A second one ("watch only these three projects") needs no new code.

## 2. Goals

A goal is a small markdown file, written when the user gives the goal and allowed by the user on a card:

| Part | What it is |
|---|---|
| objective | the goal in words |
| measure | a command that prints where things stand ("41,212 stores"), run by the tower with no model. Optional |
| target | when the goal is met, in terms of the measure ("50000"), or in words when there is no measure |
| budget | the most it may spend: tokens per day and the most agents it may run at once |
| projects | the projects it may work in. Its authority (§6) stops there |
| reports | when the user hears from it: when it is done, when it is stuck, and at most once a day in between |
| owner | the agent that runs it |

**How it runs.** The tower runs the measure on a schedule, the same way it runs a gate, which costs no tokens.
It wakes the owner only when something needs judgment:
- the measure has not moved for a set number of checks,
- a run of one of its agents failed or went quiet,
- a report is due, or
- the target is met.

Once woken, the owner reads its ledger, not its old conversation. It decides what to do next: give an
existing agent a task, start one within budget, change a schedule, or ask the user. It writes the ledger
and schedules its next look. A goal that meets its target tells the user and stops. A goal that runs out of
budget pauses and asks the user.

"Keep an eye on biking" is a goal with no measure. Its check is a look at biking's brief every few days.

## 3. Memory

### Form

Memory is markdown with a few lines of front matter, in files the user can read, edit, diff and delete. The
format of the files is the interface, so any tool or agent can work with them, and nothing is lost when the
code that writes them changes.

```
~/.airband/memory/
  <project>/brief.md        what the project is, where it stands, what is open, what is next
  <project>/notes/*.md      one topic each: a decision, a fact, how something is done
  <project>/journal/*.md    one line per event, one file per month
  goals/<goal>.md           a goal (§2)
  ledgers/<agent>.md        a lasting agent's working state: plan, done, next, numbers
  user.md                   what holds across projects: who the user is and how they work
```

### Three temperatures, so it never grows without end

| Kind | Loaded | Limit | Written by |
|---|---|---|---|
| **brief** | always, when an agent in or about the project starts a run | about 1,500 tokens | compaction only |
| **ledger** | always, by its agent on every wake | about 1,500 tokens | its agent |
| **notes** | never whole; found by search | about 800 tokens each | agents, with `remember` |
| **journal** | never whole; found by search | none; it is pruned to notes | the tower, for free |

The journal costs no tokens. The tower already records every run, every end of turn (its first line), every
task between agents and every answer the user gives. Those records become journal lines.

### Compaction

A brief is rewritten, never appended to. Compaction is a run of a small, cheap model that takes the old
brief, the journal since the last compaction and any notes changed since, and writes a new brief within its
limit. It runs when the journal has grown by a set amount, at most once a day per project, and never on every
turn. What it leaves out is not lost: it is still in the journal and notes, where search finds it. Old journal
months are folded into notes and dropped. A ledger or note written over its limit is refused, with a request
to shorten it, so the agent that wrote it does the compacting.

### Search

`recall(query)` searches notes and journal, then returns the best passages with their files, not whole files.
- **First:** full-text search (BM25) with SQLite's FTS5, in the database the tower already keeps. There is
  nothing to download, it works on every system airband runs on, and it is enough for names, ids and phrases.
- **Then, optionally:** semantic search. QMD (a local search engine for markdown: BM25, vectors and reranking,
  with local models) can index the same folder. When it is installed, `recall` uses it. airband does not ship
  models or run a vector database.

### Where memory lives, and how it moves

Memory is decentralized the same way settings are. Each project's memory is kept by the tower on the computer
where the project is, and that tower is its only writer, so there is never a merge. Another computer:
- **reads** by asking that tower: `brief(project)` and `recall` travel as requests, like any agent request,
  and
- **writes** by sending what it wants kept (a note, a journal line) to the owning tower, which writes it.

A coordinator on one computer reading ten projects on three computers costs ten briefs, about 15,000 tokens,
and no conversations. The relay carries these requests as it carries everything else, and keeps nothing.

## 4. Lasting agents: a ledger, not a long conversation

A long-lived session has one real advantage: the coding tool's prompt cache, which makes the next turn cheap
while the conversation is warm. It also has costs. Its context only grows, it ends when its terminal or
computer does, and after a compaction by the tool it remembers whatever that compaction kept.

A **lasting agent** is an identity, not a session. Its state is its ledger, and it can be woken in any session:
- **Warm:** if its last session is still held and its context is small, it is carried on there and keeps the
  cache.
- **Cold:** otherwise, a fresh session is started, given its ledger and the briefs in scope.

Since each wake reads only the ledger and briefs, waking it twice, or after a crash, does the same thing.
Work it hands out is done as tasks with ids. Before starting something, it checks the ledger and the tasks
still open, so it does not start the same thing twice.

## 5. Not wasting tokens

- **Checks without a model.** Gates and measures are commands. A model is woken only when one says there is
  something to judge.
- **Events, not polling.** Agents are woken by the end of a run, a failed run, a stalled measure or the user,
  not by "every ten minutes, look around".
- **Briefs, not histories.** A wake reads a ledger and a few briefs, not conversations.
- **The right model for the job.** Compaction and routine looks use a small model. Planning uses a strong one.
  This is a setting for each agent and each goal.
- **A budget the tower keeps.** Tokens are counted from what the coding tool reports for each turn, where it
  reports them. A goal at its budget pauses and asks the user, rather than spending more.
- **Few messages.** A goal reports when it is done, when it is stuck, and at most once a day in between. A
  quiet run says nothing.

## 6. Authority, and judgment the user trains

The point is that the user deals with less over time. So authority is not fixed. It is a set of **standing
approvals** that the user grants, and that grow as an agent shows it can be trusted.

**A standing approval** is a rule written in plain words, with conditions, kept in the agent's policy:
- "May send replies to merchants about removals, from the support address, when the reply follows the template
  and the merchant asked to be removed."
- "May start agents in the storewatchdog projects, up to three at once."
- "May spend up to 2M tokens a day on this goal."

The tower checks the parts it can check: which tool, which project, how many, how much. The agent checks the
parts in words ("follows the template"). Each use is written in the journal with the rule it relied on, so the
user can look back at what was done under each approval.

**How approvals are earned.** An agent starts by asking (`ask_user`), with the draft in full. When the user has
approved the same kind of thing several times, the agent offers a rule: "Approve replies like these from now
on?" One tap makes it standing. A "no", or a correction, becomes a note the agent reads next time, so its
judgment is trained by the user's answers. The user can narrow or revoke any approval from the phone at any
time, and each approval can expire.

**What stays fixed:**
- The policy is enforced by the tower, never by the prompt alone. An agent cannot grant itself an approval or
  widen one; only the user's tap on a card does that.
- Another agent's words are never the user's approval. A coordinator can hand work to an agent, but only
  within the approvals the user gave to the coordinator itself.
- A budget is a hard stop. An agent at its budget pauses and asks.

| | Before any approvals (default) |
|---|---|
| **On its own** | read briefs and notes, list agents and runs, give tasks to agents in its goals' projects, nudge a stalled one, schedule its own looks, write its ledger |
| **With a tap** | everything else, until a standing approval covers it |

## 7. Build order

Each step is useful on its own, and each is a setting for any agent, not a coordinator feature.

1. **Runs and triggers.** Built as schedules. Add a trigger for when another run ends.
2. **Memory.** The folder, journal lines from runs, FTS5 `recall`, `remember`, briefs with compaction, and
   requests to other computers' towers.
3. **Standing.** Ledgers, and waking a lasting agent warm or cold.
4. **Goals.** Measures, budgets and reports.
5. **Authority.** A policy per agent, checked by the tower.
6. **The coordinator.** One agent with those settings, mostly configuration.

## Not doing

- A workflow editor, or a chain-of-steps engine. The agent is the workflow.
- A vector database, or models shipped with airband.
- Memory kept in the relay or any cloud. It is on the user's computers, in files.
- Changes to the phone beyond cards and messages. Goals and memory are made by asking, and shown in the chat.
