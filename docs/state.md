# What has been tried, and what has not

Kept true as things change. A claim on this page was run, not only compiled.

## Every push

CI builds and tests on Linux, Windows and macOS, builds the radio core for Android, compiles the iPhone app and
runs its Swift tests in a simulator, and runs every end-to-end suite that needs no model: those for Linux and a Mac
on Linux, and the Windows one on Windows. Which suites there are, and what each needs, is the table in
`tools/suites.py`. The ones that need a model, Claude Code, a simulator or a Gemini key run on the computer:
`scripts/check.sh --full`. The First run workflow puts the build on a fresh Linux and Mac machine, pairs a phone
and takes it out again (`tools/e2e-first-run.sh`). `tools/e2e-reopen.py` (how soon the app shows what was said
while it was away) and `tools/soak.py` are measurements, run by hand.

## The tower

Checked on a Mac: the tower; the Claude Code adapter (a live session heard and answered end to end);
`airband report` with tmux delivery; the chat feed with scopes, group and multi-agent sends; untagged replies
finding the right agent among three; a message typed while the tower was unreachable arriving once when it
came back; launching a new agent; a retried message delivered once across a tower restart. The judging was
tried on 24 real end-of-turn messages from working sessions (`airband triage < message.txt` judges one): 10
came out fyi, 7 needs-you, 7 report.

`tools/e2e.py --claude` covers, against a throwaway tower: names, team states, pictures, links, quick messages,
routing by words within a team and across teams, a follow-up, poke, a new agent from an idea, the longer
summary for findings, what each agent is doing (read from a made-up Claude Code transcript, not yet a real
one), permission allowed, refused, refused with a reason and left unanswered, accounts against made-up logins
and a stand-in for Anthropic's servers, and a real Claude Code session whose permission prompt was allowed
from the radio.

A new agent on a named model: `/launch shop with haiku low, …` started a real Claude Code session that came up
as "Haiku 5.5 with low effort", answered, reported and signed off.

Accounts against real logins: the login in use was saved and its weekly allowance read, on one Mac with one
account. A real switch between two accounts, and `airband accounts add`, have not been run.

Commands and skills from the phone: `tools/e2e-commands.py` held a real Claude Code agent (haiku, his login, a
settings folder of the run's own) in a throwaway project with one skill. The tower listed what Claude Code's
`initialize` gave for that folder (the project's skill with its kind, source and hint, and Claude Code's own
commands), "/greet Ada" sent from the phone ran the skill, a skill added to the folder was listed on the next ask,
and "slash greet Bea" said aloud was read by the model as that skill and ran. The same run holds a real Codex
agent (codex-acp 2.8.0 over Codex 0.171, his login copied into a throwaway CODEX_HOME) and a real Antigravity CLI
agent (agy 1.5.15 on a Gemini key), each in a project with a skill of its own: each listed it as the project's,
and "/$greet Ada" (Codex) and "/greet Ada" (agy) picked from the list ran it. OpenCode 2.3.2 (throwaway XDG
folders, a free model) lists its project's command, and "/greet Ada" picked from the list ran it and its answer
came back: its protocol server ends the turn as it hands the command on and sends nothing of it after, so a held
OpenCode agent's turn is over when OpenCode's own record of the session (its database, an `idle` row after the
turn's start) says so, read again each time its folder changes, and what the turn wrote is read from there. In the simulator, against a tower holding a Claude Code agent, both ways in were
seen: "/" typed in the box (the list above the keyboard, there at once, narrowed by "/gr") and the + panel's
"Skills" entry.

On Linux the tower runs in CI under every end-to-end suite that needs no model, with stand-in agents; it has not
been used day to day there, nor with a real coding tool. On Windows CI runs the built tower under
`tools/e2e-windows.py`, with a stand-in agent it holds and a stand-in Claude Code session: the holder's named pipe
and the tower finding it again after a restart, his words reaching the session's inbox pipe token first, a
session record's start time, the session saying back on the tower's own pipe that it holds his words, and
`airband install` and `uninstall` through the task scheduler.

On a real Windows 11 computer (0.9.18, built there from source), `airband start` set up Claude Code's hooks,
registered the sign-in task and started the tower from it with no window (14 MB), paired a phone through the
relay, and a real Claude Code session checked in. It found the computer's name only after 0.9.18: before, it
asked `/bin/hostname -s`, which Windows does not have, so pairing stopped with "this computer has no name a phone
could call it by". The summaries run on the computer itself (`local.rs`) still start their server under `/bin/sh`
and unpack it with `/usr/bin/tar`, so they do not work on Windows yet. The rest was written from Windows' own
documentation and from Claude Code's Windows build, and not yet run on a Windows computer with a real tool:

- `site/install.ps1` (`irm https://airband.dev/install.ps1 | iex`) downloads the release's zip, checks it against the release's signed list of files (docs/release-signing.md), puts
  `%USERPROFILE%\.airband\bin` on his PATH and runs `airband start`.
- At sign-in Windows' task scheduler starts `airbandw.exe` (`launcher.rs`), which runs `airband run` with no
  window, its output to `airband.log`, again two seconds after it stops with an error, and in a job that ends the
  tower when the task is ended. `airband uninstall` ends and deletes the task.
- A held agent's holder listens on a named pipe (`\\.\pipe\airband-<account id>-h-<hash>`) that only his
  account can open, from this computer only; the tower checks the pipe is his account's before it says anything.
  Holders are started with no window, outside the task's job where Windows lets them leave it, and each is in a
  job of its own that ends the agent's programs with it.
- The tower gives every program it starts the PATH the registry has at that moment, and finds a program by
  PATHEXT (`npx.cmd`), never by npm's extensionless shell script.
- Claude Code's inbox there is a named pipe that wants its token first; the tower writes only to a pipe of his
  account's. A session record's start time is `procStartFt` (a FILETIME), or .NET ticks at local time.
- A session there says what came of a message (held at his computer, let in, turned away) only to a pipe a running
  process vouches for. The tower listens on a pipe of its own (`\\.\pipe\LOCAL\cc-msg-<hex>`, his account's only)
  and writes the key file that vouches for it in Claude Code's `sessions` folder (`<tower pid>.<sha256>.key`: a
  token and the tower's start time). It takes the file away when it stops, and the next tower takes away any one
  left by a tower that was ended outright (the list is `claude-keys.json` in airband's folder). This is the one
  file airband writes in Claude Code's folder while it runs; he agreed to it.
- Claude Code (2.1.139 and later) starts airband's hooks itself, with no shell (`"command": "…\airband.exe"`,
  `"args": ["hook", "claude-code", "--put-there-by-airband"]`): its shell there is Git Bash, or PowerShell where
  Git Bash is not installed, which does not run a program named in quotes. An older Claude Code, or one whose
  version cannot be read, is given `"…\airband.exe" hook …` for its shell. Hooks an earlier airband wrote for
  PowerShell are replaced. Codex and Antigravity CLI run hooks in `cmd.exe`, which runs `"…\airband.exe" hook …`.
- A program airband starts from a process with no console at all (not a hidden one) is started with a console
  that has no window (`airband_io::child::command`), so none pops up.
- Codex's server listens on a socket file there too, which the tower reaches the same way as on unix
  (`uds_windows`). Codex's server answers only a program that is not run as administrator, as the task runs it.
- Switching Claude accounts on Linux and Windows swaps Claude Code's login file (`.credentials.json` in its folder,
  or where `CLAUDE_SECURESTORAGE_CONFIG_DIR` says); saved logins are sealed in `claude-code/logins.sealed` in
  airband's folder. Where Claude Code is set to keep its login in Windows' credential store instead, a switch is
  refused. On Windows CI and on a Windows 11 computer `tools/e2e-accounts-windows.py` runs a whole switch through
  the phone's routes against made-up logins and a stand-in account service: both files written whole in Claude
  Code's own form with the rest of each kept, the account's name held in place, a switch while the login file is
  held open (it goes through when held the way Claude Code's runtime holds it, and is refused with nothing changed
  when held by a program that shares no deleting), and a login file only he can read in a folder every user can.
  Through 0.9.31 the swapped login file took its folder's access list: one he had made his alone became as open as
  its folder. Claude Code reading a swapped login file without a restart is not yet seen on a real computer.

To check on the first Windows computer: that a held agent outlives a restart of the tower under the task's job,
that the task registers for a Microsoft account, that no console window flashes, whether Smart App Control
lets an unsigned airband.exe run, that a real Claude Code session's "held" notice arrives, that open Codex
sessions are found, and that an account switch reaches a running Claude Code session.

With `airband resume on` (off unless he turns it on), chats in his terminals that a restart of the computer ended are carried on, held, with the same session and
name once the tower starts after it (`tools/e2e-restart.py`, with the restart played by dating the tower's state
back to before the boot; a restart of the tower alone carries nothing on). Not yet seen through a real restart.

An agent's questions to him, by tool. Every one of the four lets its agent ask several multiple-choice questions
at once. Each question is put to him on its own, with its answers as buttons, by the shared `adapters::ask_each`
(`ask_each_while` where the tool's own screen can answer meanwhile), and his answers go back in the shape the
tool takes. Each tool's adapter only reads its questions and writes his answers back. A question that takes
several answers (`Asked::multiple`: Claude Code's `multiSelect`, OpenCode's `multiple`/`multiselect`, an ACP form
field of `type: "array"`) is shown on the phone with each answer to mark and one Send; what he picked comes back
as a typed list (`PermissionState::picked`), sent as a list where the tool takes one, and comma-separated where
it takes words (as Claude Code's own screen gives a multiSelect answer). Not yet seen on a real agent. What each tool sends was
read from its own source in December 2026, and each was then seen working on Windows on 4 December 2026 (two
questions in one call, each answered from the phone, the agent then saying back what he chose):
- Claude Code: `AskUserQuestion` through the `PermissionRequest` hook; his answers go back as one reply
  (`one_reply`). Seen on Windows.
- Codex: its app-server's request `item/tool/requestUserInput` (questions with an `id`, `question`, `options`,
  `isOther`, `isSecret`), while the thread is flagged `waitingOnUserInput`; answered by question id (`answers`,
  his own words as `user_note: …`, as Codex's screen gives them). Put from the watcher even for a session whose
  hooks report, as no hook carries it. A question that asks for a secret leaves all of them at Codex's keyboard.
  Codex offers the tool in Plan mode (and Default with a feature on).
- OpenCode: since 2.0 its question tool waits on a form (`GET /api/session/<id>/form`, `metadata.kind`
  "question", a field for each question) answered at `POST …/form/<id>/reply` (`answer` by field key, a list for
  a multiselect field). OpenCode 1.19 (the version npm installs) lists its question tool's requests at
  `GET /api/session/<id>/question` instead (seen answering on a real 1.19.6 server, with an empty list), answered at
  `POST …/question/<id>/reply` with a list of answers for each question; both are read.
- Antigravity CLI: its `ask_question` tool. No hook answers it (as none answers its requests for leave), so in a
  terminal of his it stays at its keyboard. Held, `agy acp` asks it as an ACP form (`elicitation/create`, form
  mode), as `opencode acp` and codex-acp do theirs: the ACP client says it fills forms, puts each field to him as
  a question, and answers `accept` with his answers, or `cancel` when he gives none. An optional field for words
  right after a field of choices is that choice's note (codex-acp follows each question that takes his own answer
  with one): not asked, and his own words in place of a choice go into it.
- Seen: OpenCode 2.4.4 in a terminal of his (the form way; its server writes `service.json`, which OpenCode
  1.19.6's terminal does not, so a 1.19 session in a terminal is not seen at all, and a held `opencode acp` 1.19.6
  agent is not given the question tool); a held Codex agent (codex-acp 2.8.0 over Codex 0.174), both its questions
  it waits on and those it keeps working through, his own words reaching it as a note; a held Antigravity CLI
  agent (agy 1.5.23). Not yet seen: Codex in a terminal of his (the app-server watcher).

Moving a session between computers (`airband move`): the unit tests, run on Windows, cover both ends with two
towers in one process joined in place of a relay and a made-up tool's sessions (offered only when he lets the
computer give them away; a busy, unknown or unmovable agent refused; parts pulled only by the computer the offer
was made to; a session that changed since its offer staying; a move this computer cannot carry on ending nothing
there; a whole session pulled, put in place, and only then ended there), Claude Code's own placing of a
transcript in a throwaway folder (its project folder, each line's `cwd` moved, a long path), and a folder's work
through real git in throwaway repos (packed with his index, branch and files untouched and `.env` left behind;
checked out in his clean copy as a fast-forward with what was not committed left uncommitted; in a new worktree
when his copy has changes). Seen on Windows: a real Claude Code session (2.x) whose transcript was put, by the same rule, in the
project folder of another folder, its old one taken away, resumed with `claude -p --resume` from the new folder
and remembering what it was told. His phone's "Move to <computer>" (`POST /v1/radio/move`): a unit test asks
for a move as his phone does and sees it answered at once, then the session arrive, end where it was and its
chat there say so, and an unlinked computer refused at once; the core's test offers his other computers there
only while his computers may talk to each other. The phone's menu and question (`AgentsMenu.swift`) were written
on Windows and not built there. Not yet run: a move between two real computers through the relay.

Hand off (`POST /v1/radio/handoff`, `tools/e2e-handoff.py`, with stand-in coding tools): an agent's work goes to
a new session of another tool or the same one, with a note (the new session is told what he said word for word,
then the note, and nothing else of the conversation) or without (it is given the conversation); the new session
takes the old one's name and the old one is archived; an agent kept in memory has its file changed to the new
tool and its settings and needs no new Allow; and to a second tower through a relay, the uncommitted work arrives
in the project's folder there. The phone's card (`Handoff.swift`) is driven in the demo by `HandoffUITests`. Not
yet run: a handoff between two real computers, or with real coding tools writing the note.

## The relay

Live at `https://relay.airband.dev`: one small server in us-west-2 that keeps its channels, kept messages and
the waiting list in DynamoDB. `tools/e2e-relay.py` was run against it, against a relay on a Mac with a folder
and with real DynamoDB tables, and the store's own rules (an id kept once under five writes at once, the most a
channel may have, the count put right) against the real tables. A speech pass went through it. The deploy
workflow has shipped it from a push.

The real tower was reached through the hosted relay from the terminal client.

## The phone

The iPhone and iPad app is on the App Store. One-tap answers, reminders (with the interval shortened), an inbox merged from
two towers, the permission card, the Accounts page and what each agent is doing were seen in the simulator.
Nothing on this page records its audio, CarPlay or background behaviour on a phone. Android: no Kotlin app.

Notifications: the relay's own code was run against Apple's push service with a made-up address and got
`BadDeviceToken` back (the key, the signed pass and HTTP/2 work). `tools/e2e-push.py` (no model) runs a real
tower against a stand-in relay and opens each notification with Python's own ChaCha20-Poly1305. In the
simulator, through Apple's sandbox push service: a question arrived with the agent's name and its own answers
as buttons, tapping one answered it on the tower, and a permission card was denied from its notification. Not
seen: the production push service delivering to a phone, the move of the pairing links to the shared Keychain
group on a phone that was already paired, a typed reply, Allow behind Face ID, and the "not sent" notification.
A notification's life (radio/6): each line's notification goes under a keyed tag, and when the line stops being
news (heard, read in the chat, answered, superseded, permission ended) a sealed push under the same tag takes it
down. `e2e-push` checks this against the tower; `e2e-phone` checks it in the simulator: the extension removes
the superseded line's notification, opening a notification catches the chat up to that line, and the text read
aloud is the notification's. Not seen on a phone: the extension showing nothing for a push that takes one down.

The folder the app and its extension share (App Group `group.dev.airband`): the team colours' one move out of
the Keychain, and answer buttons kept newest first with a change number that tells a process to register again, are tested in the core
(`shared::tests`, with a stand-in for the Keychain item). The app was only compiled with it, for the simulator and
unsigned; it has not run signed with the group, on a phone or in the simulator. The group has to be made and
given to both identifiers at developer.apple.com before the next TestFlight build (`scripts/testflight.sh`).

## Homebrew

The formula was installed on a second Mac (Apple silicon, no airband on it) with
`brew install lionpal/airband/airband` from the public tap, `lionpal/homebrew-airband`, and
`airband --version` answered from Homebrew's folder. Not run: `airband install` from Homebrew's copy (its
choice of Homebrew's path has a unit test only), `brew test`, the Intel Mac binary, and the Release workflow
itself (0.1.1 was built and published by hand; the two Linux binaries printed their version in a container).
The release's own scripts (`release-files.sh`, `publish-release.sh`, `check-release.sh`, `publish-mac.sh`)
were not run against the bucket: `check-release.sh --all` was run against airband.dev (0.9.5's eight files all
served and matching), and `publish-release.sh` was seen to stop, with nothing sent, when a file was missing
from dist/.

## The listening model on the phone, as he speaks

Phonon 2.5 English was heard live on a Mac's Neural Engine and GPU by `tools/phonon-live.sh`: the app's own
NeuralEngineListening.swift, with the phone's encoders (5, 10 and 15 s), under the core's own listening, fed
two spoken recordings (7 s and 24 s) as fast as they were spoken. On the Neural Engine his words first show
half a second in, then every half second, at most a third of a second behind him, and what he said is had 0.1
to 0.4 s after he stops; the final words were the whole sentence both times. Getting it ready the first time
took 5 to 12 minutes; once compiled, 3.5 s. On the GPU (`.cpuAndGPU`) loading the three encoders took about an hour
(Core ML unpacks the model's weights on one CPU core), and then its first run stopped the process in Metal
(MPSGraph: `failed assertion shape.count = 0 != strides.count = 3`): on a Mac's GPU it does not run at all, and
is no quicker way to have it ready. The app runs it on the Neural Engine only. Not on a phone: the times
there are not measured.

## Not recorded here as run

`airband setup` and `airband keys`; the keys in the login keychain with a signed build; the direct connection
on the same network; progress notes; a speech key of his own on the phone; names kept unique across two
computers; dismissing a question.
