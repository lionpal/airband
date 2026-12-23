#!/usr/bin/env python3
"""End to end on Windows: a real tower, a throwaway home, a stand-in agent it holds, and a stand-in Claude Code
session. Run by CI on a Windows machine, and safe on his: the sign-in task it registers and removes (and takes out
again at the end whatever happened) is one of its own, named in AIRBAND_STAND_IN_TASK, never his `airband`.

    python tools/e2e-windows.py

What is Windows' own is what is tried: the holder's named pipe and the tower finding it again after a restart,
his words reaching a Claude Code session's inbox pipe with its token first, a session record's start time as a
FILETIME, the session saying back on a pipe of the tower's own (vouched for by a key file in Claude Code's folder)
that it holds his words, and `airband install` / `uninstall` through the task scheduler, with the tower then
started by it.
"""
import ctypes, hashlib, json, os, re, subprocess, sys, threading
from multiprocessing.connection import Listener

sys.stdout.reconfigure(encoding="utf-8", errors="replace")
if os.name != "nt":
    sys.exit("This suite is for Windows.")
from ctypes import wintypes

import wire
from harness import Suite, Tower, steady, until
from stand_ins.agent import given

AGENT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "stand_ins", "agent.py")


def created(pid):
    """When a process started, as Windows keeps it (a FILETIME), the way Claude Code writes it down."""
    k = ctypes.windll.kernel32
    k.OpenProcess.restype = wintypes.HANDLE
    h = k.OpenProcess(0x1000, False, pid)
    times = [wintypes.FILETIME() for _ in range(4)]
    k.GetProcessTimes(wintypes.HANDLE(h), *[ctypes.byref(t) for t in times])
    k.CloseHandle(wintypes.HANDLE(h))
    return (times[0].dwHighDateTime << 32) | times[0].dwLowDateTime


def long_path(path):
    """A folder's whole name: the temporary folder can be named in the short form (RUNNER~1), and a session's
    record names its folder in the whole one."""
    out = ctypes.create_unicode_buffer(32768)
    n = ctypes.windll.kernel32.GetLongPathNameW(path, out, len(out))
    if not n:
        raise OSError(f"Windows gave no whole name for {path}")
    return out.value


# The sign-in task of this run's own: the build with the stand-ins makes and takes out only the one named here,
# so his own `airband` task, the tower he signs in with, is never ended or deleted.
TASK = "airband-test-" + os.urandom(6).hex()
if TASK.strip().lstrip("\\").lower() == "airband":
    sys.exit("This suite would end and delete his own sign-in task (airband); it uses one of its own, or none.")


def task_there():
    return subprocess.run(["schtasks", "/Query", "/TN", TASK], capture_output=True).returncode == 0


with Suite("windows") as s:
    project = long_path(s.folder("code", "shop"))
    got = os.path.join(s.folder("got"), "said")
    tower = Tower(s, "tower", station="win", projects={"shop": project}, launcher="stand-in",
                  launchers={"stand-in": {"argv": [sys.executable, AGENT, "held", wire.BIN, "{id}", "{cwd}", got],
                                          "held": {"by": "lines", "fresh": [], "resume": [], "line": '{"text":{text}}'}}})
    tower.env.pop("AIRBAND_INTERNAL", None)
    tower.env["AIRBAND_STAND_IN_TASK"] = TASK
    home = tower.home

    # A Claude Code session open in a terminal: its record, its key file, and its inbox, a named pipe.
    barn = long_path(s.folder("barn"))
    its = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(600)"])
    s.on_end(its.kill)
    claude = os.path.join(home, ".claude")
    os.makedirs(os.path.join(claude, "sessions"))
    os.makedirs(os.path.join(claude, "projects", "barn"))
    INBOX = r"\\.\pipe\LOCAL\cc-msg-" + os.urandom(16).hex()
    inbox = Listener(INBOX, family="AF_PIPE")
    s.on_end(inbox.close)
    heard = []

    def take_inbox():
        while True:
            try:
                conn = inbox.accept()
            except OSError:
                return  # the pipe was closed: the suite is over
            try:
                heard.append(conn.recv_bytes().decode())
            except (OSError, EOFError) as e:
                print(f"  (a message on the inbox pipe could not be read: {type(e).__name__})", flush=True)
            finally:
                conn.close()
    threading.Thread(target=take_inbox, daemon=True).start()
    start = str(created(its.pid))
    with open(os.path.join(claude, "sessions", f"{its.pid}.json"), "w") as f:
        json.dump({"pid": its.pid, "sessionId": "barn-session", "cwd": barn, "procStartFt": start, "kind": "interactive", "entrypoint": "cli",
                   "messagingSocketPath": INBOX, "status": "idle"}, f)
    with open(os.path.join(claude, "sessions", f"{its.pid}.abc.key"), "w") as f:
        json.dump({"peerToken": "claude-pipe-token", "procStartFt": start}, f)
    with open(os.path.join(claude, "projects", "barn", "barn-session.jsonl"), "w") as f:
        f.write(json.dumps({"type": "user", "cwd": barn, "sessionId": "barn-session"}) + "\n")

    tower.start()
    arrived = lambda: [g["heard"] for g in given(got)]

    def agent():
        held = [a for a in tower.roster() if a.get("held")]
        return held[0] if held else None

    def sent_to(reply, ident):
        return (reply or {}).get("effect") == {"effect": "sent", "to": [ident]}

    def answered(words):
        # The stand-in logs input before it answers. A restart in that gap
        # would be a test of an interrupted turn, not delivery after restart.
        def done():
            current = agent()
            return (current and current["state"] != "working" and arrived()[-1:] == [words]
                    and any(m.get("text") == "Done: " + words for m in tower.messages()))
        return until(done, 60)

    def turns(payload):
        return [json.loads(l) for l in payload.splitlines()]

    with s.section("A Claude Code session open in a terminal"):
        one = lambda: next((a for a in tower.roster() if a.get("harness") == "claude-code"), None)
        session = s.must("it is on the radio, found by its record and its start time as Windows keeps it", until(one, 15), tower.roster())
        words = "are you there"
        told = tower.utter(words, to=[session["id"]])
        handed = until(lambda: heard and turns(heard[-1]), 15) or []
        user = next((l for l in handed if l.get("type") == "user"), {})
        s.check("until the session answers, only that session is pending",
                (told or {}).get("pending") == [session["id"]] and not told.get("effect") and not told.get("undelivered"), told)
        s.check("and reach its inbox pipe, its token first, as his line", handed[:1] == [{"type": "auth", "token": "claude-pipe-token"}] and user.get("message", {}).get("content", "").splitlines()[-1:] == [words], handed)

    with s.section("What the session says came of his words"):
        pipe = user.get("from", "")[len("uds:"):]
        key = os.path.join(claude, "sessions", f"{tower.proc.pid}.{hashlib.sha256(pipe.lower().encode()).hexdigest()}.key")
        vouch = json.load(open(key)) if os.path.isfile(key) else {}
        s.must("the message names a pipe of the tower's own, of the shape Claude Code answers", re.fullmatch(r"\\\\\.\\pipe\\LOCAL\\cc-msg-[0-9a-f]{32}", pipe) and user.get("msg_id"), user)
        s.check("a key file in Claude Code's folder vouches for it, with the tower's start time", re.fullmatch(r"[0-9a-f]{32}", vouch.get("peerToken", "")) and vouch.get("procStartFt") == str(created(tower.proc.pid)), (key, os.listdir(os.path.join(claude, "sessions"))))

        def news(token, status):
            with open(pipe, "wb", buffering=0) as p:
                p.write((json.dumps({"type": "auth", "token": token}) + "\n" + json.dumps({"type": "control", "action": "peer_message_status", "status": status, "reason": "held for him",
                         "from": "uds:" + INBOX, "orig_msg_id": user.get("msg_id"), "msgV": 1, "msg_id": os.urandom(8).hex()}) + "\n").encode())
        # his line: the one of his to that session
        mine = lambda: next((m for m in tower.messages() if m.get("his") and session["id"] in (m.get("to_agents") or [])), {})
        s.must("his line is in the chat", until(mine, 10), tower.messages())
        news("not-the-token", "held")
        s.check("news from one that does not show the token is not taken", steady(lambda: not mine().get("held_there"), 2), mine())
        news(vouch.get("peerToken", ""), "held")
        s.check("the session saying it holds his words is shown on his line", until(lambda: mine().get("held_there"), 10), mine())

    with s.section("An agent the tower runs"):
        launched = tower.utter("New chat in shop", act={"kind": "launch", "team": project, "task": "say hello to the shop"})
        s.check("it is started", ((launched or {}).get("effect") or {}).get("effect") == "launching", launched)
        me = s.must("held on a pipe of its own, and reports in", until(agent, 30), tower.roster())
        s.check("its task reaches it as his words", until(lambda: arrived() == ["say hello to the shop"]), arrived())
        s.must("the launch task was answered", answered("say hello to the shop"))
        s.check("what he says next reaches it the same way", sent_to(tower.utter("the second thing", to=[me["id"]]), me["id"]) and answered("the second thing"), arrived())

    with s.section("Through a restart of the tower"):
        tower.restart()
        s.check("the key file the stopped tower left is taken away by the next", until(lambda: not os.path.exists(key), 10), os.listdir(os.path.join(claude, "sessions")))
        s.check("the agent is still there, under the same id", until(lambda: agent() and agent()["id"] == me["id"], 20), tower.roster())
        s.check("and his words still reach it", sent_to(tower.utter("after the restart", to=[me["id"]]), me["id"]) and answered("after the restart"), arrived())
        s.check("each thing he said reached it once", len(arrived()) == len(set(arrived())), arrived())
        s.check("he can end it, and it leaves the radio", tower.http("POST", wire.path("End"), {"agent": me["id"]})[1] == {} and until(lambda: agent() is None), tower.roster())
        tower.stop()

    with s.section("Started at sign-in by the task scheduler"):
        # the task is the machine's: whatever happens, it is taken out at the end
        s.on_end(lambda: task_there() and subprocess.run([wire.BIN, "uninstall"], env=tower.env, capture_output=True))
        install = tower.run("install")
        s.check("airband install copies itself and its launcher, and registers the task", install.returncode == 0 and os.path.isfile(os.path.join(home, ".airband", "bin", "airbandw.exe")) and task_there(), install.stdout + install.stderr)
        task_log = os.path.join(home, ".airband", "airband.log")
        s.check("the task starts the tower, with no window of its own", until(lambda: tower.status() is not None, 30),
                subprocess.run(["schtasks", "/Query", "/TN", TASK, "/V", "/FO", "LIST"], capture_output=True, text=True, errors="replace").stdout[-1500:]
                + (open(task_log, encoding="utf-8", errors="replace").read()[-2000:] if os.path.exists(task_log) else "no log"))
        settings = os.path.join(claude, "settings.json")
        hooks = json.load(open(settings)) if os.path.exists(settings) else {}
        ours = [h for groups in hooks.get("hooks", {}).values() for g in groups for h in g["hooks"]]
        s.check("Claude Code is given hooks that name no shell", ours and not any("shell" in h for h in ours), ours)
        starts = next((g["hooks"][0] for g in hooks.get("hooks", {}).get("SessionStart", [])), None)
        if s.check("one of them is for a session starting", starts):
            # what Claude Code hands a hook on its standard input reaches airband: started with no shell when the
            # hook lists its arguments, as a Claude Code that can does; otherwise in Git Bash, its shell
            told = json.dumps({"hook_event_name": "SessionStart", "session_id": "hooked-session", "cwd": barn, "source": "startup"})
            git_bash = os.path.join(os.environ.get("ProgramFiles", r"C:\Program Files"), "Git", "bin", "bash.exe")
            run = [starts["command"], *starts["args"]] if "args" in starts else [git_bash, "-c", starts["command"]]
            ran = subprocess.run(run, env=tower.env, input=told, capture_output=True, text=True, creationflags=subprocess.CREATE_NO_WINDOW)
            s.check("and it runs as written, handed what Claude Code said", ran.returncode == 0 and until(lambda: [a for a in tower.roster() if a.get("id") == "hooked-session"], 10), (run, ran.stderr[-500:]))
        uninstall = tower.run("uninstall")
        s.check("airband uninstall ends the task and takes it out", uninstall.returncode == 0 and until(lambda: tower.status() is None, 15) and not task_there(), uninstall.stdout + uninstall.stderr)
