<p align="center"><img src="docs/assets/logo.svg" width="88" alt="airband"></p>

<h1 align="center">airband</h1>

<p align="center"><b>Voice-first squad comms for your coding agents.</b><br>Voice channels to manage all your agent teams.</p>

<p align="center"><a href="https://airband.dev">airband.dev</a> · <a href="https://airband.dev/architecture">How it works</a></p>

<p align="center">
  <img src="docs/assets/app.gif" width="360" alt="The feed: agents with short names report one line each, two questions come in with their answers as buttons and one gets answered, and a row of tiles at the bottom shows which agents are working">
</p>

**Your agent is waiting on you.** It asked a question at 4pm. You answer at 4:01.

**It wrote you a wall of text.** airband shows you the one question in it.

**Say your answer out loud.** It goes to the agent it's for.

**Works with Claude Code, Codex, OpenCode and Antigravity CLI.** Keep using them as you do. airband runs next to them.

## What it does

- One feed for every agent on every project: what each one reported, and what each one needs from you.
- A question arrives as one sentence with its answers as buttons. Tap one, or say it.
- A report gives the news first and names what was shipped: the commit, the pull request, the build.
- Talk without naming anyone. Your words go to the agent they are about.
- Start a new agent by saying what you want: "with Fable high, find out why checkout is slow".
- Approve or refuse a permission prompt from your phone.
- See each team's state at a glance, and what each agent is doing right now.
- An agent long at work gets a one-line note when it does something you would look for.
- Pictures an agent sends you come with its message. Keys and tokens in a message are masked.
- Several Claude accounts: see how much of each is used, and switch every running session with one tap.
- Read aloud when you can't look, with the speaker button beside the microphone.

## How it works

A small program, airband, runs on your computer next to your agents. It hears from them through
the ways each coding tool already has of reporting, decides what is worth your attention, and cuts it to a
line. Your phone pairs with it.

Messages between the two are end-to-end encrypted. On the same network the phone talks to your computer
directly. Anywhere else it goes through airband's relay, which cannot read them. You can turn the relay off
and pair the phone directly with your computer.

It is one Rust program and uses about 22 MB of memory.

## Install

You need a Mac, Linux or Windows computer with Claude Code, Codex, OpenCode or Antigravity CLI, and an iPhone. On macOS or Linux:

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
([docs/release-signing.md](docs/release-signing.md): from the first release after the key is made). The install script itself comes from airband.dev all the
same; to check it against the one on GitHub before running it:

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

The iPhone and iPad app is [on the App Store](https://apps.apple.com/app/id6836560813). You can also build it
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
- On a Linux server with no keyring, and with an unsigned build on a Mac (such as the one Homebrew installs),
  encrypted with a key made from the machine's own id: the weaker form. A copy of the folder on another machine
  opens nothing, but the id is no secret, so anyone with a copy of the folder and the id can open them.
  `airband keys` and `airband status` say which form yours are in.

Keys an older airband sealed with the id alone are sealed again under your own the first time the tower starts.
An older airband will not then read or change them: it says to run the newer one.

## From the terminal

```sh
airband status                 # who is on, and what is waiting on you
airband feed                   # the feed, in a terminal
airband send "ship it"         # say something to your agents
airband accounts               # your Claude accounts and how much of each is used
airband quick add "Make no mistakes"   # add a one-tap message
```

## Other agents

Claude Code, Codex, OpenCode and Antigravity CLI work out of the box. Anything else that can run a command can join with one line:

```sh
airband report --id "$SESSION" --harness codex --terminal tmux --pane "$TMUX_PANE" said "$LAST_MESSAGE"
```

A deeper integration is one file. See [ARCHITECTURE.md](ARCHITECTURE.md).

## More

- [ARCHITECTURE.md](ARCHITECTURE.md): what each part owns, and where a new thing goes.
- [docs/protocols.md](docs/protocols.md): the three protocols, in full.
- [docs/state.md](docs/state.md): what has been tried and what has not.

## License

[Apache 2.0](LICENSE). The name "airband" and its logo are not part of the license.

---

airband is not affiliated with Anthropic. Claude is a trademark of Anthropic.
