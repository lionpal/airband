# Design: agents that keep going

Status: proposed. Of what is here, only schedules and questions are built ([schedules.md](schedules.md)).

The user wants to hand airband a responsibility by voice ("make sure research finds every copy of our
customers' stores first, then as many fake stores and their real equivalents as it can, and reports when
asked"). Then the user wants to hear back only when they are actually needed. Someone has to hold the agents
doing the work to it, correct them, and stand in for the user on calls the user would otherwise make, such as
whether an email should go out.

The rule for this design: **airband does not model the work.** No goal schema, no measures, no workflow steps.
A model reads plain words and decides what to do. airband provides five small things that let it do that,
keep doing it, and survive a computer going away.

## The five primitives

### 1. An agent with a charter

An agent is a session of any coding tool, as now. An agent can also have a **charter**: a markdown file in its
own words, saying what it is responsible for, what it may decide for the user and what it must ask about, and
who it oversees. That file is the only "schema". Changing what an agent does means editing its charter, by
voice or by hand.

A lead (coordinator, chief of staff) is just an agent whose charter says it oversees others. Several can
exist: one for storewatchdog, one for everything.

### 2. Triggers: a prompt at a time, or on an event

A trigger gives an agent a prompt. Its "when" is either:
- **a time:** cron, every so often, or once (what schedules already do), or
- **an event:** something published on the bus (below) that matches its topic.

An optional gate command can still skip a run that has nothing to do, without a model. Nothing else is
prescribed. What a run decides (tools to call, agents to message, whether progress is good enough) is the
model's job, guided by the charter.

### 3. Events: a light bus across every computer

An event is a topic and some text: `run.failed`, `run.ended`, `agent.idle`, `mail.received`,
`computer.down`, `asked.answered`, or anything an agent or script publishes (`airband event publish
storewatchdog.removal-request "..."`). Every tower sees every event, through the relay. The tower publishes the
ones it knows about (runs, turns, questions, computers coming and going). Agents and scripts publish the rest.
Events are kept for a few days, and nothing more, so a tower that was away can catch up.

### 4. Memory, on every computer

Memory is markdown, in folders anyone can read:
- **charters:** one per agent.
- **notes:** one topic each, written with `remember`.
- **journal:** one line per event and run, written by the tower for free.
- **briefs:** a short state of each project, rewritten by compaction.

**Every tower keeps a full copy.** Memory is small text. A file has one writer at a time (the tower that
holds its agent), so copies never merge. They are replaced by the newer version, sent through the relay like
events. Search is local on each copy: full-text search in SQLite, plus semantic search when it is installed.
Compaction is a run like any other, triggered by the journal growing, so nothing grows without end.

### 5. Placement, and taking over

Each agent with a charter has a **home** computer and a list of others that may take it over. The home tower
holds a lease and renews it through the relay every minute. If the lease lapses (the computer is off, asleep
or offline), the next tower on the list takes it. It already has the charter, memory and triggers, so it starts
the agent fresh, from its charter and memory, and runs its triggers from then on. When the home computer
comes back, it gets the agent back at its next idle moment.

This is what makes a lead keep working when a computer goes down. It only reaches as far as the agent's work
does: a lead that reads memory and messages agents can move anywhere. An agent whose work is a folder, a
browser profile or a mailbox on one computer cannot. Its charter says which computers have what it needs.

## Standing in for the user

The removals agent asks the user before every email today. Under this design, its lead can be the one asked:
the removals agent's charter says "a reply goes to storewatchdog lead to check". The lead's charter says what
a good reply is and when an email is not needed at all. The lead answers, and the email goes.

The user writes that judgment once, in words, in the lead's charter, and refines it by correcting the lead.
The lead asks the user (`ask_user`, a card on the phone) only when its charter says to, or when it is unsure.
Each decision it makes for the user is a journal line, so the user can see what was decided and why. What
stays fixed, whatever a charter says:
- only the user edits a charter, or allows one written by an agent, on a card;
- an agent's words count as the user's approval only when the user's charter for that agent says so; and
- the user can stop any agent, or everything, from the phone.

## Making one by voice

"Watch storewatchdog research. It must find every copy of our customers' stores first, then as many fake
stores and their real equivalents with contacts as possible, and send reports when asked. Check on it every
couple of hours and fix what's wrong." The agent the user said this to drafts the charter and the triggers,
and the user allows them on one card. The lead starts. The user next hears from it when it needs them, or in
a report.

## What changes from what is built

Schedules become triggers with a time. Their kept runs, gates, missed-run rule and carrying sessions on all
stay. Questions stay as they are. New: charters, the event bus, replicated memory, and leases.

## Build order

1. **Events:** the bus through the relay; the tower publishes runs, turns, questions and computers;
   `publish`; triggers on events.
2. **Memory:** the folders, the journal, replication to every tower, search, `remember`, compaction.
3. **Charters and leads:** charter files, the voice-to-charter card, a lead checking another agent's work.
4. **Placement:** home, lease and takeover.

The first use is storewatchdog: a lead over research and removals, which checks their work every couple of
hours and approves replies in the user's place.
