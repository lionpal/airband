# Design: schedules, and questions he answers on purpose

Status: built, experimental. Off until he turns it on: `airband schedules on`. Tried end to end by
`tools/e2e-schedules.py`.

People who leave agents running on a computer that stays on keep doing the same three things by hand. They get
an agent to do something at a time of day or every so often. They give it a cheap check first, so it only wakes
when there is work. And they ask him before anything goes out in his name. Today the first lives in the coding
tool's own session (a cron that dies with the session, expires after a week, and leaves no record). The second
is a script the prompt tells the agent to run. The third is a question in the chat whose "yes" is matched to it
by guesswork, often relayed by another agent.

airband already has what these need: a tower that is always running and restarts itself, agents it can carry on
after a restart, a way into every tool's sessions, and cards on his phone that only he answers. So it gets three
primitives and no more. There is no workflow editor, no chain-of-steps engine, and no integrations of its own:
the agent is the workflow, and it reaches mail, chat or anything else through its own tools.

## 1. A schedule

A schedule is kept by the tower in its database, so it outlives every session, the tower and the computer.

| Part | What it is |
|---|---|
| `when` | `cron` (five fields, his computer's local time: `7,37 7-22 * * *`), `every` (minutes, counted from when the last run *ended*, for work of no set length), or `once` (a moment) |
| `prompt` | What the agent is told each time. Or a file in the project (`prompt_file`), read at each run, so the runbook lives with the code it runs |
| `gate` | Optional. A command run first, in the agent's folder. Exit 0: the agent is woken, with what it printed. Exit 1: nothing to do; no turn, nothing in the chat. Anything else, or longer than its time: the run failed, and he is told |
| target | The agent that made it (by default), or a new agent in a folder each run (`fresh`) |

**Firing.** The tower looks every fifteen seconds.
- **Still running:** a run whose last run has not ended is skipped and written down as skipped.
- **Agent busy:** a run whose agent is mid-turn waits up to 30 minutes for the turn to end, then fails.
- **Missed while the computer was off or asleep:** a cron or one-off run that is later than a run may take (60 minutes unless set) is skipped and written down as missed, since a morning's work at night is not that work. An `every` runs at once. Several missed runs are never run back to back.
- **Agent gone:** when its session has ended (the terminal closed, the computer restarted), the tower carries the session on itself, held. This is how a take-over carries one on, so the agent keeps its whole conversation.

**A run.** Each firing is a record: when it fired, how it ended (`quiet`, `skipped`, `done`, `failed`), the first
line of what the agent said, and why it failed. A run is done when the turn it started ends. A run with no end
of turn within its time (60 minutes unless set) fails. A failure is a line in his chat that notifies him; a done
run is only the agent's own words, as for any turn. "Found nothing" and "could not look" are no longer the same
thing: the gate says which.

**Who makes one.** An agent, with the `schedule` tool, when he asks it to ("every weekday at 9, …"). Nothing
runs until he allows it on a card on his phone. The card shows when it runs, which agent, the gate command
whole, and the prompt. His `airband schedules` lists them all on the computer, with each one's last runs, and
can pause, resume, run now or remove any. An agent can list them and remove its own.

## 2. A question he answers on purpose

`ask_user` puts a question on his phone as a card, with up to four answers as buttons and the exact text it is
about (a draft, a list) beneath. It answers at once with the question's id. His answer comes back to the agent
as a message, under that id, when he gives it, however long that takes (up to a day). Each question and its
answer are kept, so an agent can check that an approval is real (`get_answer`) and not words another agent
passed on. Only his own tap or words on the card answer it; no agent can.

## 3. What is left for later

- **Named locks.** "One heavy job at a time" and "one program on the browser profile". Wanted, and simple once
  runs are records. Not before a second computer needs them.
- **Schedules in the app.** The team menu could list a team's schedules. For now they are made by asking and
  shown by `airband schedules`, so nothing on the phone changes.
- **A computer that is off.** Nothing runs on a computer that is off; the relay never runs anything. That is
  the right line; a missed run is written down, so he can see it.

## Wire

- `POST /v1/agent/schedule` makes one, or replaces one of the agent's own with the same name. The answer is the
  schedule, waiting on his card.
- `GET /v1/agent/schedules` lists them, with each one's last runs.
- `POST /v1/agent/schedule/{id}` takes an action: pause, resume, run now, or remove.
- `POST /v1/agent/ask` puts a question on his phone. `GET /v1/agent/ask/{id}` says where it stands.

The MCP tools are `schedule`, `list_schedules`, `change_schedule`, `ask_user` and `get_answer`. They are listed
only while schedules are on.
