#!/usr/bin/env python3
"""End to end, for the commands and skills he picks from the phone: a real tower in a throwaway home, and a real
agent of each coding tool it holds, each in a throwaway project with one skill or command of its own that says to
answer with a mark the agent is told nowhere else.

    CARGO_TARGET_DIR=target/stand-ins tools/e2e-commands.py       a few minutes, a few small model calls

For each tool: the tower lists what the tool itself says it takes in that folder, the project's own one among
them, and picking it from the list (what the phone puts in the box, `/name ` and what he adds) runs it in the
agent, given what he added. For Claude Code also: its own commands are listed as its own, a skill added to the
project is listed on the next ask (its folder changed), and the skill asked for aloud ("slash greet …") is read by
the model as that skill and runs.

Nothing of his is read or written but what each tool needs to sign in, and nothing lands in his tools' histories:
every tool runs with this run's throwaway home as its home.
- Claude Code: a settings folder of this run's own (CLAUDE_CONFIG_DIR); his login is copied there as the file Claude
  Code reads when it has no keychain item of its own.
- Codex (through codex-acp): its home in the throwaway home (CODEX_HOME), his login (`auth.json`) copied there.
- OpenCode: its folders in the throwaway home (XDG_*), where the server `opencode acp` runs for itself keeps its
  sessions. It runs on a free model, signed in to nothing. Its protocol server ends the turn as it hands a command
  on, so what came of it is read from OpenCode's own record of the session there, once that says it is over.
- Antigravity CLI: on a Gemini API key in GEMINI_API_KEY (in the run's environment, never on a command line);
  without one its part is skipped, and said to be.
A copied login is used only while it has well over the run's length left (`lasts`): a copy that refreshes itself
changes the refresh token it shares with his own, which signs his own out. One that would need refreshing is not
used, and its part is skipped, and said to be. Copied logins are deleted at the end, whatever happened, and are
never kept with a kept folder. Nothing here touches his tower or his phone. A tool that is not installed is
skipped, and said to be. tools/suites.py runs this only where Claude Code is (`claude`).

What each agent's model writes is read only for the mark its skill or command says to answer with: a line no
agent is told anywhere else, so its being there says the skill ran.
"""
import json, os, shutil, subprocess, sys, time

import wire
from harness import Suite, Tower, until

MARK = "HELLO-SKILL-RAN"
SAYS = f"Reply with exactly this line and nothing else, with the name you were given in place of NAME: {MARK} NAME\n"
SKILL = "---\nname: greet\ndescription: Greet someone in a fixed way\nargument-hint: <name>\n---\n" + SAYS
REAL_HOME = os.path.expanduser("~")
# a copied login must not need refreshing before the run is over: a refresh of the copy signs his own out
LONGEST_RUN = 3600


def lasts(expires_at_seconds, refreshed_at_seconds=None):
    """Whether a login can be used as it is, for longer than any run: its access token is good past the run, and
    (Codex) it is not old enough for its tool to refresh it on its own (eight days)."""
    now = time.time()
    fresh = refreshed_at_seconds is None or now - refreshed_at_seconds < 7 * 86400
    return expires_at_seconds is not None and expires_at_seconds > now + LONGEST_RUN and fresh


def jwt_expiry(token):
    """When a JWT access token runs out, in seconds; None when it cannot be read. Never printed."""
    import base64
    try:
        part = token.split(".")[1]
        return json.loads(base64.urlsafe_b64decode(part + "=" * (-len(part) % 4)))["exp"]
    except (IndexError, ValueError, KeyError, TypeError):
        return None


with Suite("commands") as s:
    # as the tools name their folders: the temporary folder is a link on macOS
    code = os.path.realpath(s.folder("code"))
    config_dir = os.path.realpath(s.folder("claude-config"))
    os.chmod(config_dir, 0o700)

    def project(name, files):
        """A project of its own, under git so its top is where the tools stop looking up, with these files in it."""
        at = os.path.join(code, name)
        os.makedirs(at)
        subprocess.run(["git", "init", "-q", at], check=True)
        for path, text in files.items():
            os.makedirs(os.path.dirname(os.path.join(at, path)), exist_ok=True)
            with open(os.path.join(at, path), "w") as f:
                f.write(text)
        return at

    shop = project("shop", {".claude/skills/greet/SKILL.md": SKILL})
    loft = project("loft", {".agents/skills/greet/SKILL.md": SKILL})
    barn = project("barn", {".opencode/commands/greet.md": "---\ndescription: Greet someone in a fixed way\n---\n" + SAYS.replace("the name you were given", "this name: $ARGUMENTS. Put the name")})
    mill = project("mill", {".agents/skills/greet/SKILL.md": SKILL})

    # the model that reads what he says aloud: Claude Code as a command, with his own login, as tools/e2e.py has it
    MODEL = {"kind": "command", "offer": "own", "argv": ["env", f"HOME={REAL_HOME}", "claude", "-p", "--model", "haiku", "--no-session-persistence", "--strict-mcp-config", "--setting-sources", "project",
                                                         "--system-prompt", "You read what someone said. Reply with the JSON asked for and nothing else.", "--tools", ""]}
    # his logins are never kept, even in a kept folder: they go last, once the agents and the tower have ended
    logins = []
    s.on_end(lambda: [os.remove(login) for login in logins if os.path.exists(login)])
    tower = Tower(s, "tower", station="commands", summarizer=MODEL, projects={"shop": shop, "loft": loft, "barn": barn, "mill": mill}, launcher="claude-held")
    tower.home = os.path.realpath(tower.home)
    home = tower.home
    tower.write_config(port=wire.free_port())
    os.chmod(tower.config_path, 0o600)

    # Claude Code: its hooks, as airband puts them in his settings, report to this run's tower and nowhere else (a
    # held agent says what it said through them)
    hook = f"env HOME={home} {wire.BIN} hook claude-code"
    with open(os.path.join(config_dir, "settings.json"), "w") as f:
        json.dump({"hooks": {event: [{"hooks": [{"type": "command", "command": hook, "timeout": 10}]}] for event in ("SessionStart", "Stop", "Notification", "UserPromptSubmit", "SessionEnd")}}, f)
    with open(os.path.join(config_dir, ".claude.json"), "w") as f:
        json.dump({"hasCompletedOnboarding": True, "projects": {shop: {"hasTrustDialogAccepted": True}}}, f)
    # Codex: its home in the throwaway home, the project trusted, thinking little
    codex_home = os.path.join(home, ".codex")
    os.makedirs(codex_home)
    with open(os.path.join(codex_home, "config.toml"), "w") as f:
        f.write(f'model_reasoning_effort = "low"\n\n[projects."{loft}"]\ntrust_level = "trusted"\n')
    # Antigravity CLI: on the key in the environment, the project trusted, its first-run questions answered
    agy_state = os.path.join(home, ".gemini", "antigravity-cli")
    os.makedirs(os.path.join(agy_state, "cache"))
    with open(os.path.join(agy_state, "settings.json"), "w") as f:
        json.dump({"modelProvider": "gemini", "trustedWorkspaces": [mill]}, f)
    with open(os.path.join(agy_state, "cache", "onboarding.json"), "w") as f:
        json.dump({"consumerOnboardingComplete": True, "enterpriseOnboardingComplete": True, "onboardingComplete": True}, f)

    # the variables a Claude Code that runs this test sets for its own children, which would make an agent think it
    # is one of them; and any of his own folders for the tools, so each reads only the throwaway home
    env = {k: v for k, v in os.environ.items() if not (k.startswith("CLAUDE") or k == "CLAUDECODE" or k.startswith("XDG_") or k in ("CODEX_HOME", "AIRBAND_INTERNAL"))}
    env.update(HOME=home, CLAUDE_CONFIG_DIR=config_dir, CODEX_HOME=codex_home,
               XDG_CONFIG_HOME=os.path.join(home, ".config"), XDG_DATA_HOME=os.path.join(home, ".local", "share"),
               XDG_STATE_HOME=os.path.join(home, ".local", "state"), XDG_CACHE_HOME=os.path.join(home, ".cache"),
               # codex-acp is fetched with npx: from his npm cache, which holds packages and nothing of his
               npm_config_cache=os.path.join(REAL_HOME, ".npm"))
    if not env.get("GEMINI_API_KEY"):
        env.pop("GEMINI_API_KEY", None)
    # and, as every harness tower, served at 127.0.0.1 alone (harness.Tower)
    tower.env = {**env, "AIRBAND_STAND_IN_NO_PRIVATE_NETWORK": tower.env["AIRBAND_STAND_IN_NO_PRIVATE_NETWORK"]}

    tower.start()

    def end_held():
        for a in tower.roster():
            if a.get("held"):
                tower.http("POST", wire.path("End"), {"agent": a["id"]})
    s.on_end(end_held)

    def held(harness):
        return next((a for a in tower.roster() if a.get("held") and a.get("harness") == harness), None)

    def said_by(agent, mark):
        """The whole of what the agent wrote, for one of its messages since the start that holds `mark`."""
        for m in tower.messages():
            if m.get("agent") == agent and not m.get("his"):
                full = tower.http("GET", f"{wire.path('Message', id=m['id'])}?form=full")[1] or {}
                if mark in full.get("text", ""):
                    return full["text"]

    def listed(agent):
        code_, got = tower.http("GET", f"{wire.path('Commands')}?agent={agent}", timeout=120)
        return {c["name"]: c for c in (got or {}).get("items", [])} if code_ == 200 else {}

    def say(text, **more):
        return tower.utter(text, seconds=180, **more)

    def start(tool, folder):
        """An agent of this tool the tower starts and holds, in this folder."""
        started = say("New agent in " + os.path.basename(folder), act={"kind": "launch", "team": folder, "tool": tool, **({"model": "haiku"} if tool == "claude-code" else {})})
        agent = until(lambda: held(tool), 180)
        s.check(f"{tool}: it is started and reports in, held", agent and (started or {}).get("effect", {}).get("effect") == "launching", (started, tower.roster()))
        return agent and agent["id"]

    def picked(tool, folder, kind):
        """Its project's own one, listed by the tool and, picked from the list with a name added, runs: what it
        said comes back."""
        me = start(tool, folder)
        if not me:
            return
        # an agent held through the Agent Client Protocol lists them once its session is open
        items = until(lambda: (lambda all: all if any(n.endswith("greet") for n in all) else None)(listed(me)), 90) or listed(me)
        greet = next((c for n, c in items.items() if n.endswith("greet")), {})
        s.check(f"{tool}: the project's own {kind} is listed as the tool lists it, with its kind and source, and runs from here",
                greet.get("kind") == kind and greet.get("source") == "project" and greet.get("runs") == "here", (sorted(items), greet))
        if not greet:
            return
        # what the phone puts in the box when he picks it, and the name he adds
        reply = say(f"/{greet['name']} Ada", to=[me])
        ran = until(lambda: said_by(me, MARK), 240)
        s.check(f"{tool}: picked from the list, it runs in the agent, given what he added", ran and f"{MARK} Ada" in ran, (reply, [m["id"] for m in tower.messages()[-3:]]))

    with s.section("Claude Code, held, in a project with a skill of its own"):
        login = os.path.join(config_dir, ".credentials.json")
        me = None
        if not shutil.which("security"):
            s.skip("claude-code", "his Claude Code login is read from a Mac's keychain, and this computer has none")
        else:
            logins.append(login)
            fd = os.open(login, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
            with os.fdopen(fd, "w") as f:
                # never printed: it goes from the keychain to this file and nowhere else
                signed_in = subprocess.run(["security", "find-generic-password", "-s", "Claude Code-credentials", "-w"], stdout=f, stderr=subprocess.DEVNULL).returncode == 0
            expires = None
            if signed_in:
                try:
                    with open(login) as f:
                        expires = json.load(f)["claudeAiOauth"]["expiresAt"] / 1000
                except (ValueError, KeyError, TypeError):
                    expires = None
            if not signed_in:
                os.remove(login)
                s.skip("claude-code", "no Claude Code login in this Mac's keychain")
            elif not lasts(expires):
                os.remove(login)
                s.skip("claude-code", "his Claude Code login runs out within the hour, or says no time: a copy would refresh it and sign his own out")
            else:
                me = start("claude-code", shop)
        if me:
            items = listed(me)
            greet = items.get("greet", {})
            s.check("claude-code: its list is what Claude Code says it takes there: the project's skill, with its kind, its source and its hint",
                    greet.get("kind") == "skill" and greet.get("source") == "project" and greet.get("hint") == "<name>" and greet.get("runs") == "here", greet)
            compact = items.get("compact", {})
            s.check("claude-code: and its own commands, said to be its own, with no kind made up for them", compact.get("source") == "tool" and "kind" not in compact and compact.get("runs") == "here", compact)
            # Claude Code puts the skills of the account it is signed in with in this run's own folder by itself;
            # what must never be read is a skill from his real folder
            real = os.path.join(REAL_HOME, ".claude", "skills")
            his_own = set(os.listdir(real)) if os.path.isdir(real) else set()
            s.check("claude-code: none of his own skills is read: it has a settings folder of this run's own", not any(c.get("source") == "his" and n in his_own for n, c in items.items()), [n for n, c in items.items() if c.get("source") == "his" and n in his_own])
            reply = say("/greet Ada", to=[me])
            ran = until(lambda: said_by(me, MARK), 120)
            s.check("claude-code: picked from the list, the skill runs in the agent, given what he added", ran and f"{MARK} Ada" in ran, (reply, [m["id"] for m in tower.messages()[-3:]]))
            os.makedirs(os.path.join(shop, ".claude", "skills", "wave"))
            with open(os.path.join(shop, ".claude", "skills", "wave", "SKILL.md"), "w") as f:
                f.write("---\nname: wave\ndescription: Wave at someone\n---\nWave.\n")
            again = set(listed(me))
            s.check("claude-code: a skill added to the project is listed on the next ask: its folder changed", "wave" in again and "greet" in again, sorted(again))
            reply = say("slash greet Bea", to=[me], spoken=True)
            ran = until(lambda: said_by(me, f"{MARK} Bea"), 150)
            s.check("claude-code: asked for aloud, the model reads which skill he asked for and it runs, given what he said (model)", ran, (reply, [m["id"] for m in tower.messages()[-3:]]))

    with s.section("Codex, held through codex-acp, in a project with a skill of its own"):
        auth = os.path.join(REAL_HOME, ".codex", "auth.json")
        if not shutil.which("codex") or not shutil.which("npx"):
            s.skip("codex", "Codex or npx is not installed")
        elif not os.path.exists(auth):
            s.skip("codex", "Codex is not signed in on this computer")
        else:
            with open(auth) as f:
                a = json.load(f)
            refreshed = time.mktime(time.strptime(a["last_refresh"][:19], "%Y-%m-%dT%H:%M:%S")) - time.timezone if a.get("last_refresh") else None
            if not lasts(jwt_expiry(a.get("tokens", {}).get("access_token", "")), refreshed):
                s.skip("codex", "his Codex login would be refreshed: a copy would refresh it and sign his own out")
            else:
                copy = os.path.join(codex_home, "auth.json")
                logins.append(copy)
                fd = os.open(copy, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
                with os.fdopen(fd, "wb") as f, open(auth, "rb") as src:
                    f.write(src.read())
                picked("codex", loft, "skill")

    with s.section("OpenCode, held, in a project with a command of its own"):
        if not shutil.which("opencode"):
            s.skip("opencode", "OpenCode is not installed")
        else:
            # its protocol server ends the turn as it hands the command on: what came of it comes from its own
            # record of the session, once that says the command is over
            picked("opencode", barn, "command")

    with s.section("Antigravity CLI, held, in a project with a skill of its own"):
        if not shutil.which("agy"):
            s.skip("antigravity-cli", "agy is not installed")
        elif not env.get("GEMINI_API_KEY"):
            s.skip("antigravity-cli", "no Gemini API key in GEMINI_API_KEY")
        else:
            picked("antigravity-cli", mill, "skill")
