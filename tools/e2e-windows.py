#!/usr/bin/env python3
"""End to end on Windows: a real tower, a throwaway home, a stand-in agent it holds, and a stand-in Claude Code
session. Run by CI on a Windows machine; never on his computer (it registers and removes the sign-in task).

    python tools/e2e-windows.py

What is Windows' own is what is tried: the holder's named pipe and the tower finding it again after a restart,
his words reaching a Claude Code session's inbox pipe with its token first, a session record's start time as a
FILETIME, the session saying back on a pipe of the tower's own (vouched for by a key file in Claude Code's folder)
that it holds his words, and `airband install` / `uninstall` through the task scheduler, with the tower then
started by it.
"""
import ctypes, hashlib, json, os, re, shutil, subprocess, sys, tempfile, threading, time, urllib.request, urllib.error
from ctypes import wintypes
from multiprocessing.connection import Listener
import wire

sys.stdout.reconfigure(encoding="utf-8", errors="replace")
if os.name != "nt":
    sys.exit("This suite is for Windows.")

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TARGET = os.path.join(os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "target")), "release")
BIN = os.path.join(TARGET, "airband.exe")
PORT, OWN, RADIO = wire.free_port(), "win-own", "win-radio"
work = tempfile.mkdtemp(prefix="airband-win-")
home, project, got = os.path.join(work, "home"), os.path.join(work, "code", "shop"), os.path.join(work, "got")
for d in (os.path.join(home, ".airband"), project, got):
    os.makedirs(d)

# The stand-in agent: each message it is given is added to a file, and it reports like any agent.
AGENT = os.path.join(work, "agent.py")
open(AGENT, "w").write(r'''
import json, subprocess, sys
BIN, ID, CWD, GOT = sys.argv[1:5]
def report(*words):
    subprocess.run([BIN, "report", "--id", ID, "--harness", "stand-in", "--cwd", CWD, "--held", *words])
report("checkin")
for line in sys.stdin:
    try: m = json.loads(line)
    except ValueError: continue
    if "text" not in m: continue
    open(GOT, "a").write(json.dumps(m["text"]) + "\n")
    report("working")
    report("said", "Done: " + m["text"][:60])
report("signoff")
''')
json.dump({
    "port": PORT, "token": OWN, "radio_token": RADIO, "relay": None, "name": "Charles", "station": "win", "summarizer": {"kind": "none"}, "projects": {"shop": project},
    "launcher": "stand-in",
    "launchers": {"stand-in": {"argv": [sys.executable, AGENT, BIN, "{id}", "{cwd}", os.path.join(got, "said")],
                               "held": {"by": "lines", "fresh": [], "resume": [], "line": '{"text":{text}}'}}},
}, open(os.path.join(home, ".airband", "config.json"), "w"))
env = dict(os.environ, USERPROFILE=home, HOME=home)
env.pop("AIRBAND_INTERNAL", None)


def created(pid):
    """When a process started, as Windows keeps it (a FILETIME), the way Claude Code writes it down."""
    k = ctypes.windll.kernel32
    k.OpenProcess.restype = wintypes.HANDLE
    h = k.OpenProcess(0x1000, False, pid)
    times = [wintypes.FILETIME() for _ in range(4)]
    k.GetProcessTimes(wintypes.HANDLE(h), *[ctypes.byref(t) for t in times])
    k.CloseHandle(wintypes.HANDLE(h))
    return (times[0].dwHighDateTime << 32) | times[0].dwLowDateTime


# A Claude Code session open in a terminal: its record, its key file, and its inbox, a named pipe.
barn = os.path.join(ROOT, "target", f"e2e-win-{os.getpid()}", "barn")
os.makedirs(barn)
its = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(600)"])
claude = os.path.join(home, ".claude")
os.makedirs(os.path.join(claude, "sessions"))
os.makedirs(os.path.join(claude, "projects", "barn"))
INBOX = r"\\.\pipe\LOCAL\cc-msg-" + os.urandom(16).hex()
inbox = Listener(INBOX, family="AF_PIPE")
heard = []
def take_inbox():
    while True:
        try:
            conn = inbox.accept()
            heard.append(conn.recv_bytes().decode())
            conn.close()
        except (OSError, EOFError):
            pass
threading.Thread(target=take_inbox, daemon=True).start()
start = str(created(its.pid))
json.dump({"pid": its.pid, "sessionId": "barn-session", "cwd": barn, "procStartFt": start, "kind": "interactive", "entrypoint": "cli",
           "messagingSocketPath": INBOX, "status": "idle"}, open(os.path.join(claude, "sessions", f"{its.pid}.json"), "w"))
json.dump({"peerToken": "claude-pipe-token", "procStartFt": start}, open(os.path.join(claude, "sessions", f"{its.pid}.abc.key"), "w"))
open(os.path.join(claude, "projects", "barn", "barn-session.jsonl"), "w").write(json.dumps({"type": "user", "cwd": barn, "sessionId": "barn-session"}) + "\n")

results = []
def check(name, ok, detail=""):
    results.append((name, bool(ok)))
    print(("  ok    " if ok else "  FAIL  ") + name + (f"   [{detail}]" if detail and not ok else ""), flush=True)
def http(method, path, body=None, token=RADIO):
    req = urllib.request.Request(f"http://127.0.0.1:{PORT}{path}", method=method, data=None if body is None else json.dumps(body).encode(),
                                 headers={"authorization": f"Bearer {token}", "content-type": "application/json", wire.SCHEMA_HEADER: wire.SCHEMA, "x-airband-radio": "win", "x-airband-presence": '{"on_call":false,"showing_chat":true}'})
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            raw = r.read()
            return r.status, (json.loads(raw) if raw else None)
    except urllib.error.HTTPError as e:
        raw = e.read()
        try: return e.code, (json.loads(raw) if raw else None)
        except ValueError: return e.code, None
    except (urllib.error.URLError, ConnectionError, TimeoutError):
        return 0, None
def say(text, **more):
    body = {"text": text, "id": os.urandom(6).hex(), **more}
    for _ in range(600):
        took = http("POST", "/v1/radio/utterance", body)[1]
        if took and took["state"] == "answered": return took["reply"]["say"]
        time.sleep(0.1)
def until(what, seconds=15):
    end = time.time() + seconds
    while time.time() < end:
        v = what()
        if v: return v
        time.sleep(0.2)
    return what()
def roster():
    f = http("GET", "/v1/radio/feed?since=0")[1] or {}
    for a in f.get("roster", []):
        if isinstance(a["callsign"], dict):
            a["callsign"] = f"{a['callsign']['project']} {a['callsign']['number']}"
    return f.get("roster", [])
arrived = lambda: [json.loads(l) for l in open(os.path.join(got, "said"))] if os.path.exists(os.path.join(got, "said")) else []
def agent():
    held = [a for a in roster() if a.get("held")]
    return held[0] if held else None
up = lambda: http("GET", "/v1/status", token=OWN)[0] == 200
def start_tower():
    t = subprocess.Popen([BIN, "run"], env=env, stdout=open(os.path.join(work, "tower.log"), "a"), stderr=subprocess.STDOUT)
    if not until(up, 20):
        sys.exit("The tower did not start. Its log:\n" + open(os.path.join(work, "tower.log"), encoding="utf-8", errors="replace").read())
    return t

tower = start_tower()
try:
    print("A Claude Code session open in a terminal")
    one = lambda: next((a for a in roster() if a.get("harness") == "claude-code"), None)
    check("it is on the radio, found by its record and its start time as Windows keeps it", until(lambda: one(), 15), roster())
    callsign = (one() or {}).get("callsign", "").replace(" one", "1")
    check("his words reach its inbox pipe, its token first", say(f"@{callsign} are you there") == f"Sent to {(one() or {}).get('callsign')}." and
          until(lambda: heard and [json.loads(l) for l in heard[-1].splitlines()][0] == {"type": "auth", "token": "claude-pipe-token"} and "are you there" in heard[-1]), heard)

    print("What the session says came of his words")
    sent = [json.loads(l) for l in heard[-1].splitlines()] if heard else []
    line = next((l for l in sent if l.get("type") == "user"), {})
    pipe = line.get("from", "")[len("uds:"):]
    key = os.path.join(claude, "sessions", f"{tower.pid}.{hashlib.sha256(pipe.lower().encode()).hexdigest()}.key")
    vouch = json.load(open(key)) if os.path.isfile(key) else {}
    check("the message names a pipe of the tower's own, of the shape Claude Code answers", re.fullmatch(r"\\\\\.\\pipe\\LOCAL\\cc-msg-[0-9a-f]{32}", pipe) and line.get("msg_id"), line)
    check("a key file in Claude Code's folder vouches for it, with the tower's start time", re.fullmatch(r"[0-9a-f]{32}", vouch.get("peerToken", "")) and vouch.get("procStartFt") == str(created(tower.pid)), (key, os.listdir(os.path.join(claude, "sessions"))))
    def news(token, status):
        with open(pipe, "wb", buffering=0) as p:
            p.write((json.dumps({"type": "auth", "token": token}) + "\n" + json.dumps({"type": "control", "action": "peer_message_status", "status": status, "reason": "held for him",
                     "from": "uds:" + INBOX, "orig_msg_id": line.get("msg_id"), "msgV": 1, "msg_id": os.urandom(8).hex()}) + "\n").encode())
    mine = lambda: next((m for m in (http("GET", "/v1/radio/feed?since=0")[1] or {}).get("messages", []) if m["from"] == "you" and "are you there" in m["text"]), {})
    news("not-the-token", "held")
    time.sleep(1)
    check("news from one that does not show the token is not taken", not mine().get("held_there"), mine())
    news(vouch.get("peerToken", ""), "held")
    check("the session saying it holds his words is shown on his line", until(lambda: mine().get("held_there"), 10), mine())

    print("An agent the tower runs")
    launched = say("New agent in shop", act={"kind": "launch", "team": os.path.realpath(project), "task": "say hello to the shop"})
    check("it is started, held on a pipe of its own, and reports in", launched == "Launching in shop." and until(agent, 30), (launched, roster()))
    me = agent() or {}
    check("its task reaches it as his words", until(lambda: arrived() == ["say hello to the shop"]), arrived())
    until(lambda: agent() and agent()["state"] != "working")
    check("what he says next reaches it the same way", say("@shop1 the second thing") == "Sent to shop one." and until(lambda: arrived()[-1:] == ["the second thing"]), arrived())

    print("Through a restart of the tower")
    tower.terminate(); tower.wait(timeout=10)
    tower = start_tower()
    check("the key file the stopped tower left is taken away by the next", until(lambda: not os.path.exists(key), 10), os.listdir(os.path.join(claude, "sessions")))
    check("the agent is still there, under the same id", until(lambda: agent() and agent()["id"] == me.get("id"), 20), roster())
    check("and his words still reach it", say("@shop1 after the restart") == "Sent to shop one." and until(lambda: arrived()[-1:] == ["after the restart"]), arrived())
    check("each thing he said reached it once", len(arrived()) == len(set(arrived())), arrived())
    check("he can end it, and it leaves the radio", http("POST", "/v1/radio/end", {"agent": me.get("id")})[1] == {} and until(lambda: agent() is None), roster())
finally:
    tower.terminate()
    try: tower.wait(timeout=10)
    except subprocess.TimeoutExpired: tower.kill()

print("Started at sign-in by the task scheduler")
install = subprocess.run([BIN, "install"], env=env, capture_output=True, text=True)
check("airband install copies itself and its launcher, and registers the task", install.returncode == 0 and os.path.isfile(os.path.join(home, ".airband", "bin", "airbandw.exe")), install.stdout + install.stderr)
task_log = os.path.join(home, ".airband", "airband.log")
check("the task starts the tower, with no window of its own", until(up, 30),
      install.stdout + subprocess.run(["schtasks", "/Query", "/TN", "airband", "/V", "/FO", "LIST"], capture_output=True, text=True, errors="replace").stdout[-1500:]
      + (open(task_log, encoding="utf-8", errors="replace").read()[-2000:] if os.path.exists(task_log) else "no log"))
hooks = json.load(open(os.path.join(claude, "settings.json"))) if os.path.exists(os.path.join(claude, "settings.json")) else {}
ours = [h for groups in hooks.get("hooks", {}).values() for g in groups for h in g["hooks"]]
check("Claude Code is given hooks it runs in PowerShell", ours and all(h.get("shell") == "powershell" and h["command"].startswith("& '") for h in ours), ours)
starts = next((g["hooks"][0] for g in hooks.get("hooks", {}).get("SessionStart", [])), None)
if starts:
    # what Claude Code hands a hook on its standard input reaches airband through PowerShell
    told = json.dumps({"hook_event_name": "SessionStart", "session_id": "hooked-session", "cwd": barn, "source": "startup"})
    ran = subprocess.run(["powershell", "-NoProfile", "-Command", starts["command"]], env=env, input=told, capture_output=True, text=True)
    check("and PowerShell runs that command as written, handing it what Claude Code said", until(lambda: [a for a in roster() if a.get("id") == "hooked-session"], 10), ran.stderr[-500:])
uninstall = subprocess.run([BIN, "uninstall"], env=env, capture_output=True, text=True)
check("airband uninstall ends the task and takes it out", uninstall.returncode == 0 and until(lambda: not up(), 15) and subprocess.run(["schtasks", "/Query", "/TN", "airband"], capture_output=True).returncode != 0, uninstall.stdout + uninstall.stderr)

its.kill()
inbox.close()
shutil.rmtree(os.path.dirname(barn), ignore_errors=True)
failed = [n for n, ok in results if not ok]
print(f"\n{len(results) - len(failed)} of {len(results)} passed." + ("" if not failed else "  Failed:\n  - " + "\n  - ".join(failed) + "\nThe tower's log:\n" + open(os.path.join(work, "tower.log"), encoding="utf-8", errors="replace").read()[-4000:]))
sys.exit(1 if failed else 0)
