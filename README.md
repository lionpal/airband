<p align="center"><img src="docs/assets/logo.svg" width="88" alt="airband"></p>

<h1 align="center">airband</h1>

<p align="center"><b>Voice-first squad comms for your coding agents.</b><br>Steer dozens of agents in seconds. Hear what matters, answer out loud.</p>

<p align="center"><a href="https://airband.dev">airband.dev</a> · <a href="https://airband.dev/guide">Guide</a> · <a href="https://airband.dev/setup">Setup</a> · <a href="https://apps.apple.com/app/id6836560813">App Store</a> · <a href="https://wa.me/12245320039">Message Charles on WhatsApp</a></p>

<p align="center">
  <img src="docs/assets/app.gif" width="360" alt="The app: he tells a coordinator by voice to start two agents, one on his Mac and one on his PC; they message each other as they work, the coordinator asks one question with its answers as buttons, and he answers it with a tap and the next one by voice">
</p>

Coding agents work for a while and then stop: with a question, a permission prompt, or a report. Until you look
at that terminal, nothing moves. Most agent apps pile on more dashboards and tool-call trees, while the one real
decision stays buried in eight paragraphs of text.

airband keeps it simple. Think of air traffic control radio: every agent is on one channel, speaks up when it
needs you, and you talk back. Its question reaches you as one sentence. You answer with a tap or out loud, and
steer it along the way instead of checking in hours later after it has already wandered off. You can be on a walk,
in the car, or at your desk with dozens of them going.

- **One feed for every agent and swarm.** Steer dozens of agents across your computers and accounts, or put an
  orchestrator in charge of a whole team.
- **One sentence first.** Skip eight-paragraph replies and answer the real question. Edit the summary prompt on your
  phone, or tap for the full message.
- **Just talk back.** Name an agent from the home screen, tap a message to reply to it, or let airband figure out
  who you mean.
- **Use your existing plans.** Your Claude, ChatGPT, or Gemini subscription does the work. airband adds no
  subscription of its own, no accounts, and no analytics.
- **Private and local.** On-device listening and voice models keep your audio on your phone or Mac. Connects straight
  over local Wi-Fi or Tailscale first, or through our zero-knowledge relay. Apache 2.0 open source.
- **Serverless file transfer.** Send photos, screenshots, docs, and videos up to 600 MB straight to your computer,
  end-to-end encrypted.

It works with Claude Code, Codex, OpenCode, and Antigravity CLI (Gemini). You start them the way you always do, in
your own terminal. The ones you already have running show up.

## Try it

1. **Start the tower** on each computer your agents run on:
   - Mac or Linux: `curl -fsSL https://airband.dev/install.sh | sh`
   - Windows (PowerShell): `irm https://airband.dev/install.ps1 | iex`
2. **Get the app** to talk from:
   - **iPhone or iPad:** [TestFlight](https://testflight.apple.com/join/YFYhGZ7r), which has the latest version
   - **Mac:** [App Store](https://apps.apple.com/app/id6836560813)
   - **Windows:** `irm https://airband.dev/install-client.ps1 | iex` (Android coming soon)
3. Scan the code your tower prints. Your running agents show up, and you can start new ones from the app.

The details, and the other ways to install, are [further down](#install).

## What you can do with it

- **Run agent swarms across tools and computers.** Talk to one orchestrator and let it spin up and direct dozens of
  workers across Claude Code, Codex, OpenCode, and Gemini, or tell Claude to spin up a named Codex agent for a
  second opinion. Workers report to their lead so your phone only pings when it needs you, and every agent-to-agent
  message stays visible in your feed.
- **Answer a question or approve a command.** Questions arrive as one sentence with choices as buttons; permission
  prompts arrive with Allow, Always Allow, and Deny. Tap one, or answer out loud.
- **Talk to one agent, or to all of them.** Name an agent from the home screen, tap a message to reply to its agent,
  or tap an agent's name to stay in its chat. With nothing picked, airband works out who you mean and asks when it
  can't tell.
- **Start a new agent.** Say what you want done and in which project, or start one from the menu with your tool,
  model, and account defaults.
- **Send screenshots, markup, and large files.** Attach photos, draw on a screenshot, or send docs and videos up to
  600 MB straight to the agent's computer, end-to-end encrypted.
- **Listen instead of looking.** Turn on the speaker and it works like a call with your agents: each speaks up
  when it needs something. Works with your screen locked, on headphones, and hands-free in CarPlay.
- **Poke, pause, and switch accounts.** One tap tells stalled agents to keep going, stops a turn or sends a queued
  message now, or moves running sessions to another account when you hit a limit.
- **Use several computers.** Pair the app with each one and they show as one chat, each message marked with its
  computer. Your answer goes back to the computer that asked, and agents can pass work between computers.

## How it works

There are three pieces.

| Piece | Where it runs | What it does |
|---|---|---|
| The tower (the `airband` command) | Each computer your agents run on | Hears from your coding tools through the hooks each of them already has, writes the short version of each message, keeps the chat, and hands your answers to the right agent. |
| The app | Your iPhone or iPad, your Mac, your Windows PC | Shows the chat, listens to you and speaks to you. |
| The relay | relay.airband.dev, or your own | Carries sealed messages between an app and a tower when they are not on the same network. Optional. |

The tower is one file of about 15 MB and uses about 22 MB of memory, however many agents you run. It does not sit
between you and your agents: quit it and they keep working exactly as before. You just stop hearing from them.

One question, start to finish:

1. The agent stops. Its coding tool tells the tower.
2. The tower reads it. A small, fast model turns a screen of text into one sentence and decides whether it needs
   you or is only news.
3. It reaches your phone. If the app is closed, as a notification.
4. You answer. Tap a button, type, or talk. Speech becomes text on the phone.
5. The agent gets your words as your turn, in its own session, as if you had typed them there.

The [Guide](https://airband.dev/guide) on the website covers gestures, defaults, security, and troubleshooting.

## Private by design

Only your apps and your computers can read what your agents say and what you answer. Not us, not the relay, not
Apple. You choose how they connect when you pair.

**With the relay.** It works anywhere, and you get notifications. At home the app connects directly to your
computer. Away, messages go through the relay, end-to-end encrypted, so it carries what it cannot open.
Notifications come through Apple sealed the same way.

**Without the relay.** Nothing of yours goes through our servers. The app only ever connects directly to your
computer: on the same Wi-Fi, or anywhere if both are on Tailscale. There are no notifications this way, since
those need the relay to reach Apple. Run `airband relay off` before you pair.

Either way:

- The code you scan holds a random 32-byte secret, and every message is sealed with keys made from it. It never
  crosses a network. Treat it like a password.
- With the speech models that run on the phone, your voice never leaves it.
- Keys and tokens an agent prints are masked before they reach an app.
- There are no accounts and no analytics.
- It is all here, the relay included. You can run the relay yourself.

### Using it at work

Whether a phone may reach a work computer at all is your company's decision. What airband adds to that picture is
small: one program on the computer, run as you, that sends sealed messages to the apps you paired and to nothing
else. The strictest setup is `airband relay off`, a reading model on the computer itself (`airband setup`), and the
speech models that run on the phone. Then the only thing that leaves your devices is what your coding agents send
their own providers. The full list for a security review is at
[airband.dev/guide#privacy](https://airband.dev/guide#privacy).

## Bring your own model

airband needs a model for three jobs, and sells you none of them.

| Job | Runs on | What you can use |
|---|---|---|
| Reading: turns an agent's long message into one sentence | Your computer | The login you already have for Claude Code, Codex or OpenCode, with no key. Or a key for Anthropic, OpenAI, Google Gemini, Groq or OpenRouter. Or a model on your own machine: Qwen, or anything served by Ollama, LM Studio or llama.cpp. |
| Listening: turns what you say into text | Your phone | A model on the phone: free, and your voice never leaves it. Or a key for ElevenLabs, OpenAI, Google Gemini, Groq or Azure. |
| Speaking: reads your agents aloud | Your phone | A model on the phone: free. Or a key for ElevenLabs, OpenAI, Google Gemini or Azure. |

With Claude Code you need no keys at all: until you choose otherwise, airband reads with Claude Haiku, the small,
cheap model, through the Claude login you already have.

## Install

You need a Mac, Linux, or Windows computer with Claude Code, Codex, OpenCode, or Antigravity CLI, and the app on iPhone, iPad, Mac, or Windows. On macOS or Linux:

```sh
curl -fsSL https://airband.dev/install.sh | sh
```

Or with [Homebrew](https://brew.sh): `brew install lionpal/airband/airband && airband start`.

On Windows 10 or 11, in PowerShell (no administrator needed):

```powershell
irm https://airband.dev/install.ps1 | iex
```

It puts airband in `%USERPROFILE%\.airband\bin`, adds that folder to your PATH (open a new window for `airband`
to work by name), starts it each time you sign in to Windows through the task scheduler (a task named `airband`,
run as you, with no window) unless you say not to, and shows the QR code. Its log is `%USERPROFILE%\.airband\airband.log`. It starts at
sign-in, not at power-on: with no one signed in, it is not running.

That is the **tower**: airband itself, on each computer your agents run on. On Windows there is also the
**client**, the airband app for Windows (`apps/windows`), to follow and talk to your agents from a PC as the phone
does. It is optional and does not replace the tower: a PC your agents run on needs the tower too. In PowerShell:

```powershell
irm https://airband.dev/install-client.ps1 | iex
```

It installs into `%LOCALAPPDATA%\Programs\airband` with airband in the Start menu, and opens it; run it again to
update (the client says when a new version is ready, and its Update does that for you). Pair it by pasting the
link `airband pair` prints. It is not signed yet: PowerShell's download is not stopped by SmartScreen, but a browser's
would be, so there is no link to the zip.

Each release's list of files is signed with airband's release key, which airband.dev never holds, and the install
lines and the client's own updates take a download only when that signature holds and the list names it
([docs/release-signing.md](docs/release-signing.md): from the first release after the key is made). From then on airband
also updates itself, within minutes of a release (it looks every quarter hour, and waits at most ten minutes for a busy agent), putting the version before back if the new one
does not come up (`airband update off` turns that off; [docs/compatibility.md](docs/compatibility.md)). The install
script itself comes from airband.dev all the same; to check it against the one on GitHub before running it:

```sh
curl -fsSL https://airband.dev/install.sh -o install.sh
curl -fsSL https://raw.githubusercontent.com/lionpal/airband/main/site/install.sh | cmp - install.sh && sh install.sh
```

Every file the Release workflow builds is attested, so you can tie a download to the commit and the run that built
it: `gh attestation verify <file> --repo lionpal/airband --signer-workflow lionpal/airband/.github/workflows/release.yml`.


`airband start` connects the coding tools it finds, asks whether airband starts at login (return: yes; macOS,
Linux with systemd, and Windows through its task scheduler) and shows a QR code for your phone's camera. Run with
nobody at the keyboard, or by the install line with `--no-start-at-login` (`-NoStartAtLogin` in PowerShell), it
does not ask. Change it later with `airband startup on` or `airband startup off`. What writes the summaries,
what speaks and what listens are chosen in the app, on first run and later under Settings.

Listening and the voice are the phone's: a model that runs on it, or a service it reaches with a key you
enter in the app. Nothing about either is set on the computer. What writes the summaries can also be chosen
at the computer, with `airband setup`, which tries the choice with a real call. One of the choices for
summaries is Alibaba Qwen 3.5 4B, which airband downloads (2.7 GB) and runs on the computer itself, so no
message leaves it: on a Mac with Apple silicon, and on Windows (on its graphics card, through Vulkan). Run
`airband setup` again to change it. Until you choose, a computer with Claude Code on it writes them with Claude
Haiku through your own Claude login, on a Mac, Linux or Windows alike.

Then start your coding agent the way you always do. Each session shows up in the app under its project.
In Codex, type `/hooks` once and trust airband's hooks.
For OpenCode, use version 2 or later (from its releases or its own installer): the 1.x that npm installs
(`opencode-ai`) does not let airband see a session in its own window, and an agent airband starts with it cannot
ask you questions.
In Claude Code, if your sessions run without permission prompts, add `"crossSessionInbound": "accept"` to
`~/.claude/settings.json`. Without it, what you say from the app waits at the computer for you to approve it
(Claude Code 2.1.331 and later). It also lets any Claude Code session there message another without asking you.
`airband start` says so when it is missing.

```sh
airband pair [name]     # pair another phone
airband relay off       # no relay: the phone reaches this computer on its network or over Tailscale
airband relay on        # airband's relay again (or `airband relay <url>` for your own)
airband lan off         # never answer the phone on the local network
airband resume on       # after this computer restarts, bring back the chats that were open in your terminals
airband install         # restart airband; run it after `brew upgrade airband`
airband uninstall       # run it before `brew uninstall airband`
```

Pair again after changing the relay. Without one there are no notifications: they need the relay to reach
Apple.

Or build it yourself, with Rust:

```sh
git clone https://github.com/lionpal/airband.git && cd airband
cargo build --release -p airband-cli
target/release/airband setup     # copies the binary to ~/.airband/bin first
```

On Windows you need [Rust](https://rustup.rs) and Visual Studio's C++ build tools (the "Desktop development
with C++" workload, which rustup offers to install). Then, in PowerShell:

```powershell
git clone https://github.com/lionpal/airband.git; cd airband
cargo build --release -p airband-cli
.\target\release\airband.exe start   # copies airband.exe and airbandw.exe to %USERPROFILE%\.airband\bin
```

`airband start` does not change your PATH (the install script does): add `%USERPROFILE%\.airband\bin` to it
yourself to run `airband` by name.

The iPhone, iPad, and Mac app is [on the App Store](https://apps.apple.com/app/id6836560813). You can also build it
yourself with `scripts/build-apple.sh` and Xcode.

## Keys

Each key you give is kept once, under a name, and goes only to the provider it is for.

```sh
airband keys                          # every key by name and what uses it, never its value
airband keys add <provider>           # paste its key (one per provider); choose what uses it with airband setup
airband keys remove <name>
```

Keys are never written in `~/.airband/config.json`. On a Mac, a build signed with a developer certificate
(`scripts/sign-mac.sh`) keeps them in your login keychain. Everywhere else they are in `~/.airband/keys.sealed`:

- On Windows, sealed under your Windows sign-in (the Data Protection API). They open only in a session you
  signed in to with your password, PIN or face: at the computer, over Remote Desktop, and the airband that
  starts at sign-in. Over SSH signed in with a key they do not, and a command that needs them says so.
- On Linux with a desktop, sealed with a key kept in your login keyring (the Secret Service). The tower waits
  for the keyring to be unlocked (logging in at the computer does that) before it starts.
- On a Linux server with no keyring, sealed with a key systemd keeps for your user (`systemd-creds --user`,
  systemd 256 and later): with the machine's TPM where it has one, and a host key only root can read. A copy of
  the folder opens nothing, here as another user or anywhere else.
- With an older systemd and no keyring, and with a Mac build you made yourself and did not sign (the releases
  and Homebrew's are signed), encrypted with a key made from the machine's own id: the weaker form. A copy of
  the folder on another machine opens nothing, but the id is no secret, so anyone with a copy of the folder and
  the id can open them. `airband keys` and `airband status` say which form yours are in.

Keys an older airband sealed with the id alone are sealed again under your own the first time the tower starts.
An older airband will not then read or change them: it says to run the newer one.

## From the terminal

```sh
airband status                 # who is on, and what is waiting on you
airband feed                   # the feed, in a terminal
airband send "ship it"         # say something to your agents
airband accounts               # your Claude accounts and how much of each is used
airband accounts add           # keep a login you are signed in to here, or sign in to another
airband quick add "Make no mistakes"   # add a one-tap message
```

## Other agents

Claude Code, Codex, OpenCode and Antigravity CLI work out of the box. Anything else that can run a command can join with one line:

```sh
airband report --id "$SESSION" --harness codex --terminal tmux --pane "$TMUX_PANE" said "$LAST_MESSAGE"
```

A deeper integration is one file. See [ARCHITECTURE.md](ARCHITECTURE.md).

## The code

The rules are written once in Rust. Each app is a thin layer that draws them.

| Folder | What is in it |
|---|---|
| `crates/airband-core` | The message formats, pairing and encryption, and the catalog reader. |
| `crates/airband-io` | Files, the network client and fetching the catalog, so the core touches neither disk nor network. |
| `catalog` | The data that describes each coding tool, terminal and speech model. Adding one is usually a file here, not code. |
| `crates/airband-cli` | The `airband` command: the tower and the adapters for each coding tool. Mac, Linux and Windows. |
| `crates/airband-radio` | Everything an app does that is not drawing: the chat's rules, sending and retrying, listening and speaking. |
| `apps/apple` | The iPhone, iPad and CarPlay app in Swift, with the Mac app in `apps/apple/Mac`. |
| `apps/windows` | The Windows app, drawn with WinUI 3. |
| `crates/airband-relay` | The relay. Run your own with `airband relay <address>`. |
| `infra`, `site`, `scripts`, `tools` | Hosting, the website and install scripts, and the checks, releases and end-to-end tests. |

airband was built on airband. The agents that wrote it, on a Mac and a Windows PC, were run from a phone, mostly
by voice, and passed work to each other the way this page describes.

More to read:

- [ARCHITECTURE.md](ARCHITECTURE.md): what each part owns, and where a new thing goes.
- [docs/protocols.md](docs/protocols.md): the three protocols, in full.
- [docs/state.md](docs/state.md): what has been tried and what has not.

## License

[Apache 2.0](LICENSE). The name "airband" and its logo are not part of the license.

---

airband is not affiliated with Anthropic, OpenAI, OpenCode or Google. Claude is a trademark of Anthropic; Codex is a trademark of OpenAI.
