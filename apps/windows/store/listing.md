# airband in the Microsoft Store: the listing

What to paste into Partner Center, under the app's submission → Store listings → English (United States). It
follows the App Store's listing (apps.apple.com/app/id6836560813), in Windows' terms, with what only a phone does
(the car, the lock screen) left out. Each field's limit is Partner Center's.

## Product name

    airband

(Reserved in Partner Center: see README.md. The App Store's is "airband - agents on air"; the Store shows the
reserved name only.)

## Short description (1,000 characters at most; shown first on the listing)

    Voice-first squad comms for your coding agents.

## Description (10,000 characters at most)

    airband is a group chat and voice line to the coding agents running on your computers. Hear what they finished, answer their questions, and allow or deny what they want to run, from its window or straight from a Windows notification.

    Talk or type. Listening and speaking can run entirely on your PC, or use a service you choose with your own key.

    Messages that go through our relay are end-to-end encrypted, so we can't read them. No accounts, no analytics. Open source.

    Needs a Mac, Windows or Linux computer running airband: this PC or another. Install it with one line from airband.dev, run "airband pair", and paste the link it prints.

## What's new in this version (1,500 characters at most)

    airband is now on Windows: the chat with every coding agent on your computers, in a window, in Windows notifications, and a keystroke away.

## Product features (up to 20, 200 characters each)

1. One chat with every coding agent on your computers: Claude Code, Codex, OpenCode and Antigravity CLI.
2. Answer a question with one click or out loud, and allow or deny what an agent wants to run.
3. A Windows notification when an agent needs you, with its answers as buttons and a box to reply in.
4. Talk from any app with Ctrl+Shift+Space, or from Talk in the menu of airband's taskbar button.
5. The grid (Ctrl+G): every agent at work or waiting on you, at a glance.
6. Waits in the notification area with its window closed, with how many agents wait on you on its taskbar button.
7. Start a new agent from the app.
8. Listening and speaking on your PC, or with a service such as ElevenLabs, OpenAI, Gemini or Azure, with your own key.
9. Pictures, files, links, code and tables, shown as they were meant to be.
10. End-to-end encrypted through our relay, or straight to your computer on your network or over Tailscale. No accounts, no analytics.

## Search terms (up to 7)

    coding agents
    AI agents
    voice chat
    push to talk
    agent notifications
    developer tools
    terminal

Left out on purpose: the agents' own names (Claude Code, Codex). They are in the description and features, where
they say what airband works with; as search terms, the Store can count another company's trademark as misleading.

## Copyright and trademark info

    © 2026 Lols Lol, Co. airband is not affiliated with Anthropic, OpenAI, OpenCode or Google. Claude is a trademark of Anthropic; Codex is a trademark of OpenAI.

## Addresses

| Field | Value |
|---|---|
| Privacy policy URL | https://airband.dev/privacy |
| Website | https://airband.dev |
| Support contact info | https://airband.dev/support (or hi@airband.dev) |

The privacy policy speaks of the phone only: "Listening and speaking happen on your phone", and notifications that
"come through Apple". Before the Store listing goes live it should say the same of the Windows app: listening and
speaking happen on the PC (or go from the PC to the service he picked, with his key), the Windows app's
notifications are shown by the app itself and go through no one, and its files are kept on the PC, sealed for him
by Windows (the Data Protection API).

## Properties (Partner Center → the submission → Properties)

| Field | Value |
|---|---|
| Category | Developer tools |
| Privacy: does the product access, collect or transmit personal information? | Yes (the microphone; messages to his own computers; audio or text to a speech service he picks with his own key), so the privacy policy URL is required |
| System requirements | Minimum: Microphone (recommended, not required: he can type). Windows 10 version 2004 (build 19041) or later, x64 or Arm64 |
| Display mode / Xbox / HoloLens | Leave off: Windows desktop only (the package says Windows.Desktop) |

## Age ratings (the IARC questionnaire in Partner Center)

Category: Productivity/utility app (not a game, not a browser, not social). The answers that apply:

- Violence, fear, sexual content, language, controlled substances, gambling: none.
- Does the app let users interact or exchange content with other people? **No**: he talks with coding agents on his
  own computers, paired by a link he makes himself; there is no other person, no account and no directory.
- Does it share the user's location? **No.**
- Does it allow purchases of digital goods? **No.**
- Unrestricted internet access (a web browser or search engine inside the app)? **No**: a link opens in his own
  browser.

That gives the lowest rating everywhere (IARC 3+, ESRB Everyone, PEGI 3), as on the App Store (4+).

## The restricted capability (Submission options → "Why does your app need runFullTrust?")

    airband is a desktop app (WinUI 3 on the Windows App SDK). It runs as a full-trust desktop program to keep an icon in the notification area while its window is closed, to hear its Talk keys (Ctrl+Shift+Space) from any app when the user turns that on, to record from the microphone the user picks, and to keep its connections to the user's own computers open while it waits for their coding agents.

## Screenshots (Windows desktop: 1 to 10, PNG, at least 1366 × 768)

Taken of the Store's own package, installed on this PC under a test identity, at 1628 × 1128. They are in
`screenshots/`, in the order to upload, each with its caption:

1. `screenshots/1-chat.png`: "Every coding agent on your computers, in one chat."
2. `screenshots/2-grid.png`: "The grid: who is at work, and who waits on you."
3. `screenshots/3-chat-wide.png`: "Answer with one click, or out loud. Allow or deny in one."
4. `screenshots/4-settings.png`: "Your voice, your keys, your settings." (taken before the app stopped opening at
   sign-in: take it again, without that switch)

The agents in them are the sample agents the app can show before it is paired (named "demo shop" and "demo site",
as on the website's pictures), and the first shows that list's way out of them in its left column. Better ones,
for Charles to take of his own copy paired with his computers, with real agent names:

- the chat with a question waiting, its answers as buttons;
- a Windows notification of an agent's question, with its buttons (Win+Shift+S, a region around the notification);
- the grid with several agents at work;
- the notification area's icon with its tile open;
- Settings, Listening, with the models to choose from.

## Store logos (optional; Partner Center → Store listings → Store logos)

`art/box-art-1080x1080.png` (1:1 box art) and `art/poster-art-720x1080.png` (2:3 poster art): the app's icon on its
own ground. Without them the Store uses the package's own logo.
