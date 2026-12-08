# How airband should feel

The experience is the product. Other tools can match any feature list; airband wins by how little it asks of
the user. Every feature is judged by what it costs the user in taps, words read and interruptions for each
useful result.

**Nothing to configure, nothing to check, only things to answer.** The user talks; agents work; what reaches
the user is short, plain, and answered with one tap or one sentence.

## Rules

1. **One place.** Everything comes to the user in the feed and on the phone. No dashboards to visit, no task
   boards, no settings screens as the way something gets done. A page (Agents, Settings) is for looking and
   for stopping things, never the only way in: whatever it does can also be said in chat.
2. **Only what needs the user.** Quiet by default. A worker reports to its lead; the lead brings the user only
   what needs them. Lines that need nothing are quiet: they wake nothing and are not read aloud.
3. **Plain words.** Say what happened and what it means, the way a capable person would say it. No ids,
   paths, flags, TOML, JSON, model names or error codes on the surface; they sit one tap below for whoever
   wants them. Never assume the user's gender.
4. **Short first, detail below.** One line that stands on its own, then more on a tap. Read aloud, the first
   line is all that is heard.
5. **One tap to answer.** A question comes with its answers (Allow / Deny, the two or three real choices). A
   sentence works too. Never ask for what airband can work out or default.
6. **Defaults, not choices.** The user's defaults (coding tool, model, permission mode) apply everywhere
   unless they say otherwise. Ask only what changes the outcome.
7. **Honest.** Say what is guaranteed and what is only promised; say when something failed, and what to do.
   Never let something break silently. Never claim more than airband can keep.
8. **The same thing looks the same everywhere.** An agent's card is one card: on the Allow card, in the
   Agents list, at the top of its chat.
9. **Calm, not gamey.** No levels, scores, badges or decorations. Like an ID badge or a contact card: who it
   is, what it does, how it's doing.
10. **Easy to stop.** Pause, stop and undo are always one tap away, and say what they will do.
11. **Nothing reported back.** airband never collects telemetry or analytics. What works is learned by using it
    and from talking to people, never from data taken off their machines.

## Agent cards

Every agent is shown as a card, made once in the radio core (`DeskAgentCard`, on each `DeskMember` and each
`DefinedAgent`) so every app shows the same words. A session he started says who and where it is: its tool, model
and effort, its computer and team. A named agent (one defined in memory) says more, below: named agents persist and
act on their own, so their cards say what they are for, when they run and what they may do.
Every card says, in a few plain words, what the agent is working on and what it did lately (`working_on`, `lately`):
what it is doing now, else what he last asked it; and the start of the newest thing it said. The card is drawn in
the app's own look: its badge large in its team's colour (its picture when it has one, changed by tapping it, which
opens the system's Take Photo / Photo Library / Choose File), its computer drawn as its picture, a dot and a word for
how it is doing, and no ids, paths or model names. The Agents page shows each agent as its card.

Compact (the Agents list, a worker under its lead):

> **watchdog** · runs storewatchdog · every 2 hours · last run 20 min ago
> on the Mac mini

Full (tap the compact card; at the top of its chat; on the Allow card):

- **Name, and one line of what it's for** (its purpose).
- **When it runs**, in words: "every 2 hours, and when its workers report."
- **Where**, in words: the computer, then the coding tool and model only if they are not the user's defaults.
- **May decide / Asks you / Never**, a few words a line. A "never" airband enforces is marked so (a small
  lock); one that is only the agent's word is not. No legend is needed beyond that.
- **Its team**: who it reports to, or its workers as small chips.
- **How it's doing**: last run and what came of it, next run. A failure is said plainly, with what to do.
- **State** only when it is not simply on: paused, waiting for your Allow, can't run (and why, in words).
- **Actions**: Pause / Run now / Change. Change opens a conversation, not a form.

On the Allow card the same card is shown, the changed lines marked, with Allow and Deny. The file, whole, is
one tap below for whoever wants it.
