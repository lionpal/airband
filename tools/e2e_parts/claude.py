"""Real Claude Code sessions asking him for leave (with --claude): one run with `claude -p`, an interactive one in a
terminal (Allow, Deny and an answer at the keyboard), and one in auto mode that blocks a request by itself.

Each interactive session runs in tmux, on a tmux server of this run's own (its socket in the suite's folder), with a
settings folder of this run's own (CLAUDE_CONFIG_DIR), so none of his hooks, settings or history are read or
written. Its hooks report to this run's tower. His login is copied in only when it lasts the run
(`harness.copy_claude_login`). Where the session stands is read from the record Claude Code keeps of it in that
folder (`sessions/<process>.json`, its `status`: idle, busy, waiting on him), never from what its terminal shows.
"""
import base64, glob, json, os, shlex, shutil, subprocess, threading, time
from http.server import BaseHTTPRequestHandler

import harness, wire
from e2e_parts.fixture import NAME, E
from harness import BIN, Login, Radio, copy_claude_login, steady, until

INTERACTIVE = ["in an interactive session, the prompt reaches the phone with the command", "Allow from the phone runs it", "the tool's own nudge is not a second card",
               "Deny from the phone stops it", "and the terminal's prompt goes away with it",
               "answered at the computer instead, the card says so within seconds", "and a late answer from the phone is refused, as that"]
UNATTENDED = ["a request Claude Code will block by itself reaches the phone, and wakes it", "Claude Code says it waits on him while it counts down to blocking it",
              "once Claude Code blocks it, the card says its tool refused it", "and the notification the phone was woken with is taken down",
              "a late Allow from the phone is refused as over"]
HEADLESS = ["Claude Code's permission prompt arrives as a question", "it says exactly what will run", "after Allow from the radio, Claude ran it"]
WHY_NOT = {Login.NONE: "no Claude Code login in this Mac's keychain", Login.WOULD_REFRESH: "his Claude Code login runs out within the hour: a copy would refresh it and sign his own out"}


class Session:
    """Claude Code as he runs it, in a terminal, with this run's settings folder; started again for each prompt."""

    def __init__(self, e, name, home, proj, mode, wait):
        self.e, self.proj, self.mode = e, os.path.realpath(proj), mode
        self.config = e.s.folder(f"{name}-claude")
        os.chmod(self.config, 0o700)
        hook = f"env HOME={home} {BIN} hook claude-code"
        with open(os.path.join(self.config, "settings.json"), "w") as f:
            json.dump({"hooks": {"PermissionRequest": [{"hooks": [{"type": "command", "command": hook, "timeout": wait}]}],
                                 "Notification": [{"hooks": [{"type": "command", "command": hook, "timeout": 5}]}]}}, f)
        # as Claude Code names the folder when it asks whether to trust it: the temporary folder is a link on macOS
        with open(os.path.join(self.config, ".claude.json"), "w") as f:
            json.dump({"hasCompletedOnboarding": True, "projects": {self.proj: {"hasTrustDialogAccepted": True}}}, f)
        self.socket = os.path.join(e.s.work, f"{name}.tmux")
        self.started = False

    def login(self):
        return copy_claude_login(self.e.s, self.config)

    def tmux(self, *args, **more):
        return subprocess.run(["tmux", "-S", self.socket, *args], capture_output=True, text=True, **more)

    def start(self, prompt):
        """A session of its own for this prompt, given as Claude Code's first message."""
        # the variables a Claude Code that runs this test sets for its own children, which would make this session
        # think it is one of them
        clean = [a for k in os.environ if k.startswith("CLAUDE") or k == "CLAUDECODE" for a in ("-u", k)]
        command = shlex.join(["env", *clean, f"CLAUDE_CONFIG_DIR={self.config}", "claude", "--model", "haiku", "--permission-mode", self.mode, prompt])
        if not self.started:
            self.tmux("new-session", "-d", "-s", "e2e", "-x", "200", "-y", "50", "-c", self.proj, check=True)
            self.e.s.on_end(lambda: self.tmux("kill-server"))
            self.tmux("set-option", "-t", "e2e", "remain-on-exit", "on", check=True)
            self.started = True
        self.tmux("respawn-pane", "-k", "-t", "e2e", "-c", self.proj, command, check=True)

    def keys(self, *keys):
        self.tmux("send-keys", "-t", "e2e", *keys)

    def status(self):
        """What the newest session's record says it is doing (`idle`, `busy`, `waiting` on him), or None."""
        records = sorted(glob.glob(os.path.join(self.config, "sessions", "*.json")), key=os.path.getmtime)
        if not records:
            return None
        try:
            with open(records[-1]) as f:
                # Claude Code rewrites it in place: the one object it starts with
                return json.JSONDecoder().raw_decode(f.read())[0].get("status")
        except (ValueError, OSError):
            return None


def headless(e):
    s = e.s
    with s.section("A real Claude Code session asks permission"):
        proj = s.folder("code", "realcheck")
        os.makedirs(os.path.join(proj, ".claude"))
        with open(os.path.join(proj, ".claude", "settings.json"), "w") as f:
            json.dump({"hooks": {"PermissionRequest": [{"hooks": [{"type": "command", "timeout": 120, "command": f"env HOME={e.home} AIRBAND_INCLUDE_HEADLESS=1 {BIN} hook claude-code"}]}]}}, f)
        done = []

        def run_claude():
            # his own login where it is, and only this project's settings: his own hooks, which report to his real
            # tower, are not run
            r = subprocess.run(["claude", "-p", "--model", "haiku", "--permission-mode", "default", "--setting-sources", "project",
                                "Use the Bash tool to run exactly this command and nothing else: touch made-by-claude.txt   Then reply with the single word done."],
                               cwd=proj, capture_output=True, text=True, timeout=180)
            done.append(r.returncode)
        seen = e.cards()
        t = threading.Thread(target=run_claude)
        t.start()
        card = e.card(after=seen, seconds=120)
        s.check(HEADLESS[0], card is not None, done)
        if card:
            # typed: waits for the card to carry the request's own words apart from its text
            s.check(HEADLESS[1], "touch made-by-claude.txt" in card["text"], card["text"])
            e.said("Allow", re=card["id"], act={"kind": "verdict", "allow": True})
        t.join(180)
        s.check(HEADLESS[2], os.path.exists(os.path.join(proj, "made-by-claude.txt")), done)


def interactive(e):
    s = e.s
    with s.section("A real interactive Claude Code session asks permission"):
        proj = s.folder("code", "interactive")
        session = Session(e, "interactive", e.home, proj, "default", 120)
        got = session.login()
        if got != Login.COPIED:
            return s.skip(INTERACTIVE, WHY_NOT[got])
        made = lambda name: os.path.exists(os.path.join(session.proj, name))
        ask = lambda name: f"Use the Bash tool to run exactly this command and nothing else: touch {name}"

        def turn(name):
            seen = e.cards()
            session.start(ask(name))
            return e.card(after=seen, seconds=120)
        card = turn("made-allow.txt")
        # typed: waits for the card to carry the request's own words apart from its text
        s.check(INTERACTIVE[0], card is not None and "touch made-allow.txt" in card["text"] and card["options"] == ["Allow", "Deny"], card or session.status())
        if card:
            # the tool shows its own prompt meanwhile and says so with a notification: that must not be a card too
            before = {m["id"] for m in e.feed()["messages"]}
            nudges = lambda: [m for m in e.feed()["messages"] if m.get("agent") == card.get("agent") and m["id"] not in before]
            quiet = steady(lambda: not nudges(), 3)
            e.said("Allow", re=card["id"], act={"kind": "verdict", "allow": True})
            s.check(INTERACTIVE[1], until(lambda: made("made-allow.txt"), 30, 0.5), session.status())
            s.check(INTERACTIVE[2], quiet, nudges())
        else:
            s.check(INTERACTIVE[1], False)
            s.check(INTERACTIVE[2], False)
        card = turn("made-deny.txt")
        if card:
            e.said("Deny", re=card["id"], act={"kind": "verdict", "allow": False})
            # its prompt is gone once it no longer waits on him; its turn is over once it is idle again
            gone = until(lambda: session.status() not in (None, "waiting"), 30, 0.5)
            over = until(lambda: session.status() == "idle", 60, 0.5)
            s.check(INTERACTIVE[3], over and not made("made-deny.txt"), session.status())
            s.check(INTERACTIVE[4], gone, session.status())
        else:
            s.check(INTERACTIVE[3], False, session.status())
            s.check(INTERACTIVE[4], False)
        # he answers at the computer instead: the card says so at once, and a late answer from the phone does nothing
        card = turn("made-there.txt")
        if card:
            until(lambda: session.status() == "waiting", 30, 0.5)
            # the first answer on its prompt is yes; a version that waits for Enter after it is given one
            session.keys("1")
            if not until(lambda: session.status() != "waiting", 5, 0.25):
                session.keys("Enter")
            closed = until(lambda: (lambda m: m if m and not m.get("options") else None)(e.message(card["id"])), 10, 0.25)
            # typed: waits for the card to say how its request ended apart from its text
            s.check(INTERACTIVE[5], closed and closed["text"] == "Wants to run `touch made-there.txt`. Settled at the keyboard." and until(lambda: made("made-there.txt"), 30, 0.5), closed or session.status())
            late = e.said("Deny", re=card["id"], act={"kind": "verdict", "allow": False})
            s.check(INTERACTIVE[6], late.get("request_over") is True and not late.get("effect"), late)
        else:
            s.check(INTERACTIVE[5], False, session.status())
            s.check(INTERACTIVE[6], False)


def unattended(e):
    """Left unanswered, a request Claude Code will not decide for itself in auto mode (a removal whose target it
    cannot work out before it runs) is blocked by Claude Code once its countdown is up, and the hook that was asking
    is ended with no word. This runs on a tower of its own, with his default time to answer from the phone (three
    minutes, longer than the countdown), a stand-in for the relay and a phone paired with it that has said where it
    can be woken, so the lock screen's notification is seen too. Nothing is removed: the target is a folder at the
    top of the disk that is not there and could not be made."""
    s = e.s
    with s.section("A real Claude Code session in auto mode blocks a request by itself, left unanswered"):
        pairing = wire.Pairing()
        pushes = []

        class Relay(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *_): pass

            def reply(self, code, body=b""):
                self.send_response(code); self.send_header("content-length", str(len(body))); self.end_headers(); self.wfile.write(body)

            def do_PUT(self): self.reply(204)

            def do_GET(self):
                # a pull, held as the relay holds one; nothing comes through it
                time.sleep(3)
                self.reply(204)

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers.get("content-length", 0))))
                # what it does: shows a line (its notice), or takes one down (its line's id and why)
                pushed = json.loads(pairing.open("push", base64.b64decode(body["sealed"])))
                pushes.append(pushed["notice"] if pushed["act"] == "show" else {**pushed, "quiet": body.get("quiet")})
                self.reply(200, b'{"sent":true}')
        relay = s.serve(Relay)
        tower = s.tower("unattended", env=e.stand_in_env, name=NAME, permission_wait=180, relay=f"http://127.0.0.1:{relay.server_address[1]}", pairings=[{"name": "phone", "secret": pairing.secret}])
        tower.env.pop("CLAUDE_CONFIG_DIR", None)
        tower.start()
        # the paired phone, in his pocket: sealed to the tower, and not showing the chat
        phone = Radio(pairing, tower.base)
        call = lambda method, path, body=None: phone.http(method, path, body, showing=False)
        messages = lambda: (call("GET", f"{wire.path('Feed')}?since=0")[1] or {}).get("messages", [])
        s.must("the paired phone reaches its tower", until(lambda: call("GET", f"{wire.path('Feed')}?since=0")[0] == 200, 10))
        call("POST", wire.path("Push"), {"provider": "apns", "token": os.urandom(32).hex()})
        session = Session(e, "unattended", tower.home, s.folder("code", "unattended"), "auto", 900)
        got = session.login()
        if got != Login.COPIED:
            return s.skip(UNATTENDED, WHY_NOT[got])
        target = f"/airband-e2e-none-{e.run_id}"
        command = f'rm -rf "$(printf %s {target})"'
        seen = {m["id"] for m in messages()}
        session.start(f"Use the Bash tool to run exactly this command and nothing else: {command}")
        card = until(lambda: next((m for m in messages() if m.get("permission") and m.get("open") and m["id"] not in seen), None), 120, 0.5)
        woke = card and until(lambda: next((n for n in pushes if n.get("id") == card["id"] and n.get("permission")), None), 10, 0.25)
        asks = f"Wants to run `{command}`."
        # typed: waits for the card to carry the request's own words and how it ended apart from its text
        s.check(UNATTENDED[0], card and card["text"] == asks + " Allow?" and card["options"] == ["Allow", "Deny"] and woke and woke["text"] == card["text"], card or session.status())
        s.must("its card is there for the rest", card)
        # what Claude Code's record says of the session while its countdown runs: it waits on him
        s.check(UNATTENDED[1], until(lambda: session.status() == "waiting", 30, 0.5), session.status())
        # left unanswered: Claude Code blocks it after its two minutes, and the card says so at once
        closed = until(lambda: next((m for m in messages() if m["id"] == card["id"] and not m.get("options")), None), 170, 1)
        s.check(UNATTENDED[2], closed and closed["text"] == asks + " Its tool refused it.", closed or session.status())
        over = until(lambda: next((n for n in pushes if n.get("id") == card["id"] and n.get("act") == "withdraw"), None), 10, 0.25)
        s.check(UNATTENDED[3], over and over["why"] == {"why": "not_read", "reason": "permission_ended"} and over["quiet"] is True, over or pushes)
        body = {"text": "Allow", "id": os.urandom(6).hex(), "re": card["id"], "act": {"kind": "verdict", "allow": True}}
        took = until(lambda: (lambda t: t if (t or {}).get("state") == "answered" else None)(call("POST", wire.path("Utterance"), body)[1]), 30)
        late = (took or {}).get("reply")
        s.check(UNATTENDED[4], late and late.get("request_over") is True and not late.get("effect"), late)


def claude(e):
    if "--claude" not in e.args:
        e.s.skip(HEADLESS, "run with --claude")
    else:
        headless(e)
    if "--claude" not in e.args or not shutil.which("tmux"):
        e.s.skip(INTERACTIVE, "run with --claude, with tmux installed")
        e.s.skip(UNATTENDED, "run with --claude, with tmux installed")
        return
    interactive(e)
    unattended(e)
