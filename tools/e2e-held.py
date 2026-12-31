#!/usr/bin/env python3
"""End to end, for agents the tower runs itself: a real tower, a throwaway home, and a stand-in agent.

    tools/e2e-held.py

The stand-in (tools/stand_ins/agent.py, held) is a small program that does what a held agent's program must: it
reads one message a line on standard input for as long as it runs, and reports to the tower like any other agent
(`airband report`). Asked to "work N", it is busy for N seconds first. So everything about holding an agent can
be tried in seconds and with no model: his words arriving as they are, what he says meanwhile waiting its turn,
taking one back, stopping it, the rest then read together, the agent going on through a restart of the tower,
and ending it. tools/stand_ins/acp.py stands in for an agent that speaks the Agent Client Protocol.
"""
import base64, http.server, json, os, shutil, signal, socket, subprocess, sys, tempfile, threading, time

import wire
from harness import BIN, Suite, until
from stand_ins import websocket
from stand_ins.agent import answer, given

HERE = os.path.dirname(os.path.abspath(__file__))
AGENT, ACP = os.path.join(HERE, "stand_ins", "agent.py"), os.path.join(HERE, "stand_ins", "acp.py")


def running(pattern):
    """The ids of the processes whose command line has this in it: a path of this run's own folder, so another
    suite's never match."""
    return subprocess.run(["pgrep", "-f", pattern], capture_output=True, text=True).stdout.split()


def holder(ident):
    return running("hold --sock .* --id " + ident)


# A stand-in for OpenCode's server: the few calls the tower's watcher makes, answered from what the test sets.
class Fake:
    sessions, messages, pending, replies, prompts, unauthorised = [], {}, {}, [], [], 0
    # how many times the tower has listed the sessions: what a wait for "its watcher has looked again" waits on
    listed = 0
    password = os.urandom(8).hex()


class OpenCode(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def answer(self, code, body=None):
        self.send_response(code); self.send_header("content-type", "application/json"); self.end_headers()
        if body is not None: self.wfile.write(json.dumps(body).encode())
    def allowed(self):
        ok = self.headers.get("authorization") == "Basic " + base64.b64encode(f"opencode:{Fake.password}".encode()).decode()
        if not ok: Fake.unauthorised += 1; self.answer(401)
        return ok
    def do_GET(self):
        if not self.allowed(): return
        parts = self.path.split("?")[0].strip("/").split("/")
        if parts == ["api", "session"]:
            Fake.listed += 1
            return self.answer(200, {"data": Fake.sessions})
        if len(parts) == 4 and parts[3] == "message": return self.answer(200, {"data": Fake.messages.get(parts[2], [])})
        if len(parts) == 4 and parts[3] == "permission": return self.answer(200, {"data": Fake.pending.get(parts[2], [])})
        self.answer(404)
    def do_POST(self):
        if not self.allowed(): return
        parts, body = self.path.strip("/").split("/"), json.loads(self.rfile.read(int(self.headers.get("content-length") or 0)) or b"{}")
        if len(parts) == 4 and parts[3] == "prompt": Fake.prompts.append((parts[2], body["text"])); return self.answer(200, {})
        if len(parts) == 6 and parts[5] == "reply":
            Fake.replies.append((parts[4], body)); Fake.pending[parts[2]] = [r for r in Fake.pending.get(parts[2], []) if r["id"] != parts[4]]
            return self.answer(204)
        self.answer(404)


# Codex: a server of its own on a socket file, speaking JSON-RPC over a WebSocket, that says which threads are
# loaded and what each one's newest turn has come to.
class Codex:
    # how many times the tower has asked for a thread's turns: what a wait for "it has looked again" waits on
    turns_read = 0
    # the newest turn of each thread: one that was over before the tower started
    turns = {"thread-open-before": {"id": "turn-before", "status": "completed", "items": [{"type": "agentMessage", "id": "i0", "text": "SAID BEFORE THE TOWER STARTED"}]}}
    loaded = ["thread-open-before", "thread-of-a-subagent"]
    threads = {}

    @staticmethod
    def serve(conn):
        try:
            websocket.open_raw(conn)
            while (got := websocket.recv(conn)) is not None:
                op, body = got
                if op != 1:
                    continue
                m = json.loads(body)
                if "id" not in m:
                    continue
                send = lambda reply: websocket.send(conn, json.dumps({"id": m["id"], **reply}))
                if m["method"] == "initialize": send({"result": {}})
                elif m["method"] == "thread/loaded/list": send({"result": {"data": list(Codex.loaded), "nextCursor": None}})
                elif m["method"] == "thread/read": send({"result": {"thread": Codex.threads[m["params"]["threadId"]]}})
                elif m["method"] == "thread/turns/list":
                    Codex.turns_read += 1
                    send({"result": {"data": [t for t in [Codex.turns.get(m["params"]["threadId"])] if t], "nextCursor": None}})
                else: send({"error": {"code": -32601, "message": "not known"}})
        except (ConnectionError, OSError, StopIteration):
            pass
        finally:
            conn.close()


# Claude Code: what came through each session's socket, one list of JSON lines per message.
class Claude:
    lines = []


def listen(path, take):
    """A socket file of this suite's own, each connection handed to `take` on a thread of its own."""
    server = socket.socket(socket.AF_UNIX)
    server.bind(path)
    server.listen(8)
    def accept():
        while True:
            try:
                conn, _ = server.accept()
            except OSError:
                return
            threading.Thread(target=take, args=(conn,), daemon=True).start()
    threading.Thread(target=accept, daemon=True).start()
    return server


def take_claude(conn):
    data = b""
    while chunk := conn.recv(65536):
        data += chunk
    conn.close()
    Claude.lines.append([json.loads(l) for l in data.decode().splitlines() if l.strip()])


def named(f):
    """The roster sends each agent's callsign as its typed parts; here each is also given the text it is shown as
    and its team's name, as the checks read them."""
    for a in (f or {}).get("roster", []):
        if isinstance(a["callsign"], dict):
            parts = a["callsign"]
            a["parts"], a["callsign"], a["group"] = parts, f"{parts['project']} {parts['number']}", parts["project"]
    return f or {"roster": [], "messages": []}


with Suite("held") as s:
    work = s.work
    project, got = s.folder("code", "shop"), s.folder("got")
    said_file, acp_notes, queued_file = os.path.join(got, "said"), os.path.join(got, "acp"), os.path.join(got, "codex-queue")
    # Folders sessions were open in are not under the system's temporary folders, where nothing is offered as a
    # place to start an agent: beside the build, removed at the end.
    lasting = tempfile.mkdtemp(prefix="e2e-held-", dir=os.path.dirname(wire.BUILT))
    s.on_end(lambda: shutil.rmtree(lasting, ignore_errors=True))
    barn, loft, hay = (os.path.join(lasting, n) for n in ("barn", "loft", "hay-store"))
    # each a project of its own, as on his computer: beside the build they are inside airband's own checkout,
    # which would make them one project and so one team
    for d in (barn, loft, hay):
        os.makedirs(d)
        subprocess.run(["git", "init", "-q", d], check=True)
    # a socket's path cannot be long
    short = tempfile.mkdtemp(prefix="ab", dir="/tmp")
    s.on_end(lambda: shutil.rmtree(short, ignore_errors=True))

    fake = s.serve(OpenCode)
    os.makedirs(os.path.join(work, "state", "opencode"))
    with open(os.path.join(work, "state", "opencode", "service.json"), "w") as f:
        json.dump({"url": f"http://127.0.0.1:{fake.server_address[1]}", "password": Fake.password}, f)

    tower = s.tower(station="held", projects={"shop": project}, launcher="stand-in", launchers={
        "stand-in": {"argv": [sys.executable, AGENT, "held", BIN, "{id}", "{cwd}", said_file],
                     "held": {"by": "lines", "fresh": [], "resume": [], "line": '{"text":{text}}', "stop": '{"stop":"{id}"}'}},
        "stand-acp": {"harness": "stand-acp", "held": {"by": "acp", "program": [sys.executable, ACP, acp_notes]}},
        "broken": {"harness": "broken", "held": {"by": "acp", "program": [sys.executable, "-c", "import sys; sys.stderr.write('you are not signed in\\n'); sys.exit(3)"]}}})
    tower.write_config(port=wire.free_port())
    home = tower.home
    tower.env["XDG_STATE_HOME"] = os.path.join(work, "state")
    tower.env.pop("AIRBAND_INTERNAL", None)

    # Sessions that are already open when the tower starts, as each tool keeps its own record of them.
    its = subprocess.Popen(["sleep", "600"])
    s.on_end(its.kill)
    started = subprocess.run(["ps", "-p", str(its.pid), "-o", "lstart="], capture_output=True, text=True, env=dict(os.environ, LC_ALL="C", TZ="UTC")).stdout.strip()
    inbox = listen(os.path.join(short, "claude.sock"), take_claude)
    s.on_end(inbox.close)
    claude_home = os.path.join(home, ".claude")
    os.makedirs(os.path.join(claude_home, "sessions")); os.makedirs(os.path.join(claude_home, "projects", "-barn"))
    record = os.path.join(claude_home, "sessions", f"{its.pid}.json")
    def claude_record(**more):
        with open(record, "w") as f:
            json.dump({"pid": its.pid, "sessionId": "claude-open-before", "cwd": barn, "procStart": started, "kind": "interactive", "entrypoint": "cli", "status": "idle",
                       "messagingSocketPath": os.path.join(short, "claude.sock"), "name": "barn-a1", "nameSource": "derived", **more}, f)
    claude_record()
    with open(os.path.join(claude_home, "sessions", f"{its.pid}.abc.key"), "w") as f:
        json.dump({"peerToken": "claude-socket-token", "procStart": started}, f)
    # a one-off run has a record too, and is not his to talk to
    with open(os.path.join(claude_home, "sessions", "1.json"), "w") as f:
        json.dump({"pid": its.pid, "sessionId": "claude-one-off", "cwd": barn, "procStart": started, "kind": "interactive", "entrypoint": "sdk-cli", "messagingSocketPath": os.path.join(short, "claude.sock")}, f)
    for folder, name, cwd in (("-barn", "claude-open-before", barn), ("-gone", "old", os.path.join(lasting, "pulled-down")), ("-scratch", "passing", s.folder("code", "scratch"))):
        os.makedirs(os.path.join(claude_home, "projects", folder), exist_ok=True)
        with open(os.path.join(claude_home, "projects", folder, f"{name}.jsonl"), "w") as f:
            f.write(json.dumps({"type": "user", "cwd": cwd}) + "\n")

    # Codex's server, its `queue` command (how his words get in), and a file per session that says where it was
    Codex.threads = {"thread-open-before": {"id": "thread-open-before", "cwd": loft, "parentThreadId": None, "ephemeral": False, "model": "gpt-stand-in", "name": "Made up by Codex", "status": {"type": "idle"}},
                     "thread-of-a-subagent": {"id": "thread-of-a-subagent", "cwd": loft, "parentThreadId": "thread-open-before", "ephemeral": False, "status": {"type": "idle"}}}
    codex_home = short
    os.makedirs(os.path.join(codex_home, "app-server-control")); os.makedirs(os.path.join(codex_home, "sessions", "2026", "11", "21"))
    with open(os.path.join(codex_home, "sessions", "2026", "11", "21", "rollout-a.jsonl"), "w") as f:
        f.write(json.dumps({"type": "session_meta", "payload": {"id": "thread-open-before", "cwd": loft}}) + "\n")
    daemon = listen(os.path.join(codex_home, "app-server-control", "app-server-control.sock"), Codex.serve)
    s.on_end(daemon.close)
    programs = s.folder("bin")
    with open(os.path.join(programs, "codex"), "w") as f:
        f.write(f"#!{sys.executable}\nimport json, sys\nopen({queued_file!r}, 'a').write(json.dumps(sys.argv[1:]) + '\\n')\n")
    os.chmod(os.path.join(programs, "codex"), 0o755)
    tower.env.update(CODEX_HOME=codex_home, PATH=programs + os.pathsep + tower.env["PATH"])
    # anything a stand-in left running when the suite stops early: found by this run's own files, and no other way
    s.on_end(lambda: [os.kill(int(pid), signal.SIGTERM) for pid in running(said_file) + running(acp_notes)])

    def feed():
        return named(tower.http("GET", wire.path("Feed") + "?since=0", radio="held")[1])
    def say(text, **more):
        """He says something: (the id it was said under, the reply once it is answered)."""
        ident = os.urandom(6).hex()
        took = until(lambda: (lambda t: t if (t or {}).get("state") == "answered" else None)(tower.http("POST", wire.path("Utterance"), {"text": text, "id": ident, **more}, radio="held")[1]), 60)
        return ident, (took or {}).get("reply") or {}
    def effect(text, **more):
        """What came of something he said, as data."""
        return say(text, **more)[1].get("effect")
    def sent(*ids):
        return {"effect": "sent", "to": list(ids)}
    class launching(dict):
        """A launching effect, matched whatever new agent id it names (`agent`, added within the version)."""
        def __init__(self, team, task, **settings):
            super().__init__({"effect": "launching", "team": team, "task": task, **settings})
        def __eq__(self, other):
            return isinstance(other, dict) and {k: v for k, v in other.items() if k != "agent"} == dict(self)
        __hash__ = None
    def call(path, body):
        return tower.http("POST", wire.path(path), body, radio="held")
    arrived = lambda: [g["heard"] for g in given(said_file)]
    def agent():
        held = [a for a in feed()["roster"] if a.get("held")]
        return held[0] if held else None

    tower.start()

    with s.section("Sessions that were open before the tower started"):
        one = lambda harness: next((a for a in feed()["roster"] if a.get("harness") == harness), None)
        s.must("a Claude Code session is on the radio with nothing typed in it, in its folder's team", until(lambda: one("claude-code"), 10) and one("claude-code")["callsign"] == "barn one", feed()["roster"])
        s.must("so is a Codex session, and a subagent's thread and a one-off run are not", until(lambda: one("codex"), 10) and one("codex")["callsign"] == "loft one" and len(feed()["roster"]) == 2, feed()["roster"])
        s.check("each is shown doing nothing, as its tool says, not working", one("claude-code")["state"] == "idle" and one("codex")["state"] == "idle", feed()["roster"])
        s.check("a name Codex made up for a thread is not taken for one he gave", one("codex")["parts"].get("named") is False, one("codex"))
        # what it says is read from Codex's server: this session's hooks were never trusted, so none report
        codex_said = lambda text: [m for m in feed()["messages"] if m.get("agent") == "thread-open-before" and m["text"] == text]
        # not said again however often the tower looks: it has looked twice more since this point
        looked = Codex.turns_read
        until(lambda: Codex.turns_read >= looked + 2)
        s.check("what it had said before the tower started is not said again", not codex_said("SAID BEFORE THE TOWER STARTED"), feed()["messages"])
        Codex.turns["thread-open-before"] = {"id": "turn-1", "status": "inProgress", "items": [{"type": "userMessage", "id": "i1", "content": []}]}
        s.check("a Codex session with no hooks reporting is seen to be working, by Codex's own server", until(lambda: one("codex")["state"] == "working", 10), one("codex"))
        # An async question arrives in the same turn, without setting waitingOnUserInput.
        items = Codex.turns["thread-open-before"]["items"]
        items.append({"type": "agentMessage", "id": "ask-1", "delivery": "async", "text": "Publish?", "questions": [{"title": "Publish?", "options": ["Publish", "Wait"]}]})
        card = until(lambda: next((m for m in feed()["messages"] if m.get("open") and m["text"] == "Publish?"), None), 10)
        s.must("an async Codex question appears while the agent keeps working", card and card["options"] == ["Publish", "Wait"])
        say("Wait", re=card["id"])
        queued = lambda: [json.loads(l) for l in open(queued_file)] if os.path.exists(queued_file) else []
        def answered_async():
            for args in queued():
                if args and "<send_user_message_question_reply>" in args[-1]:
                    payload = json.loads(args[-1].split("<send_user_message_question_reply>")[1].split("</")[0])
                    return args[1:3] == ["--thread", "thread-open-before"] and payload[0]["answer"] == "Wait" and json.loads(payload[0]["questionItemId"]) == ["request_user_input_async", "ask-1", 0]
            return False
        s.must("the phone answer is queued on the asking thread with the original question id", until(answered_async, 10))
        Codex.turns["thread-open-before"] = {"id": "turn-1", "status": "completed", "items": [{"type": "agentMessage", "id": "i2", "text": "Looking."}, {"type": "commandExecution", "id": "i3", "command": "ls"}, {"type": "agentMessage", "id": "i4", "text": "TWO BOXES IN THE LOFT"}]}
        s.check("and what it says when its turn is over arrives: the last thing it wrote", until(lambda: codex_said("TWO BOXES IN THE LOFT"), 10) and one("codex")["state"] != "working", [m["text"] for m in feed()["messages"]])
        # the same turn told by its hook as well, as one whose hooks do report would: taken once
        hooked = tower.http("POST", wire.agent_path("Events"), {"schema": wire.AGENT_SCHEMA, "agent": {"id": "thread-open-before", "harness": "codex"}, "event": {"type": "said", "text": "TWO BOXES IN THE LOFT", "turn": "turn-1"}}, token=tower.own)
        looked = Codex.turns_read
        until(lambda: Codex.turns_read >= looked + 2)
        s.check("the same turn said by its hook too is taken once", hooked[0] == 200 and len(codex_said("TWO BOXES IN THE LOFT")) == 1, [m["text"] for m in feed()["messages"]])
        Codex.turns["thread-open-before"] = {"id": "turn-2", "status": "failed", "error": {"message": "THE MODEL COULD NOT BE REACHED"}, "items": []}
        # marked as a failed turn by its note; the tool's own words are what the line ends with
        failed = lambda: [m for m in feed()["messages"] if m.get("agent") == "thread-open-before" and m.get("note") == "turn-failed" and m["text"].endswith("THE MODEL COULD NOT BE REACHED")]
        s.check("a turn that failed is told to him as one, in Codex's own words", until(failed, 10), [m["text"] for m in feed()["messages"]])
        claude_id, codex_id = one("claude-code")["id"], one("codex")["id"]
        def through_socket():
            last = Claude.lines[-1] if Claude.lines else []
            # his words end the turn, as he said them, after the line that says who they are from
            return len(last) == 2 and last[0] == {"type": "auth", "token": "claude-socket-token"} and last[1]["type"] == "user" and last[1]["message"]["role"] == "user" and last[1]["message"]["content"].rsplit("\n\n", 1)[-1] == "are you there"
        _, told = say("@barn1 are you there")
        s.check("until the session answers, only that session is pending",
                told.get("pending") == [claude_id] and not told.get("effect") and not told.get("undelivered"), told)
        s.check("his words reach the Claude Code session through its own socket, with its token first, as they are",
                until(through_socket), Claude.lines)
        s.check("and the Codex session through Codex's own queue, as one argument", effect("@loft1 what is in the loft") == sent(codex_id) and
                until(lambda: queued()[-1:] == [["queue", "--thread", "thread-open-before", "--resume", "--message", "what is in the loft"]]), queued())
        claude_record(name="barn removals", nameSource="user")
        s.check("a name he gives a session afterwards is taken up", until(lambda: one("claude-code")["callsign"] == "barn removals", 10), one("claude-code"))
        recent = tower.http("GET", wire.path("Recent"), radio="held")[1]["folders"]
        by = {r["folder"]: r for r in recent}
        s.check("the folders his coding tools have worked in are listed, each with the tools and its team", by.get(barn, {}).get("tools") == ["claude-code"] and by[barn]["team"] and by[barn]["name"] == "barn"
                and by.get(loft, {}).get("tools") == ["codex"] and by[loft]["name"] == "loft" and by[barn]["at"] > 0, recent)
        s.check("one that is gone is left out, and so is anything in the temporary folders", not [r for r in recent if r["folder"] == os.path.join(lasting, "pulled-down") or (r["folder"].startswith(work) and not r["team"])], recent)
        tower.stop()
        Codex.loaded = []
        tower.start()
        s.check("one that closed while the tower was away is signed off when it is back", until(lambda: one("codex") is None, 10) and one("claude-code"), feed()["roster"])
        os.remove(record)
        s.check("and one that closes is signed off, though it said nothing", until(lambda: one("claude-code") is None, 10), feed()["roster"])
        projects = (tower.status() or {}).get("projects", {})
        made = call("Project", {"name": "loft", "folder": projects["loft"]})[1] if "loft" in projects else {}
        s.must("a new agent can be started by name in a folder a tool has worked in", (made or {}).get("effect") == launching("loft", False) and until(agent), (projects, made, feed()["roster"]))
        call("End", {"agent": agent()["id"]}); until(lambda: agent() is None)

    with s.section("An agent the tower runs"):
        s.must("it is started by the tower and reports in, marked as held", effect("New chat in shop", act={"kind": "launch", "team": os.path.realpath(project), "task": "say hello to the shop"}) == launching("shop", True) and until(agent), feed()["roster"])
        me = agent()
        s.check("its task reaches it as his words and nothing else", until(lambda: arrived() == ["say hello to the shop"]), arrived())
        until(lambda: agent()["state"] != "working")
        s.check("what he says next reaches it the same way", effect("@shop1 the second thing") == sent(me["id"]) and until(lambda: arrived()[-1:] == ["the second thing"]), arrived())

    with s.section("While it is in the middle of something"):
        from_it = lambda: [m for m in feed()["messages"] if m.get("agent") == me["id"]]
        until(lambda: agent()["state"] != "working")
        say("@shop1 work 30 on the long job")
        until(lambda: agent()["state"] == "working")
        first, _ = say("@shop1 FIRST afterthought")
        second, _ = say("@shop1 SECOND afterthought")
        mine = lambda ident: next((m for m in feed()["messages"] if m["id"] == ident), {})
        s.check("what he says waits its turn, and says so", mine(first).get("queued") and mine(second).get("queued") and "FIRST afterthought" not in arrived(), (mine(first), arrived()))
        s.check("he can take one back", call("Unsend", {"message": first})[1] == {} and mine(first).get("cancelled") and not mine(first).get("queued"), mine(first))
        s.check("but only once", wire.refusal(call("Unsend", {"message": first})[1]))
        # stopped at once: the turn it was 30 seconds into ends stopped, as it says itself
        s.check("he can stop it, at once", call("Stop", {"agent": me["id"]})[1] == {} and until(lambda: [m for m in from_it() if m["text"] == "Stopped part way."], 10), [m["text"] for m in from_it()])
        s.check("what was still waiting is then given to it, and what he took back is not", until(lambda: arrived()[-1:] == ["SECOND afterthought"]) and "FIRST afterthought" not in arrived(), arrived())
        s.check("and his message no longer says it is waiting", until(lambda: not mine(second).get("queued")), mine(second))
        until(lambda: [m for m in from_it() if m["text"] == answer("SECOND afterthought")] and agent()["state"] != "working", 10)
        s.check("one that is doing nothing cannot be stopped", wire.refusal(call("Stop", {"agent": me["id"]})[1]))
        say("@shop1 work 2 on a short job")
        until(lambda: agent()["state"] == "working")
        say("@shop1 LATER: one more thing")
        s.check("with nobody stopping it, what waited is given to it when it finishes", until(lambda: arrived()[-1:] == ["LATER: one more thing"], 12), arrived())

    with s.section("Through a restart of the tower"):
        until(lambda: agent()["state"] != "working")
        say("@shop1 work 6 across the restart")
        until(lambda: agent()["state"] == "working")
        say("@shop1 SAID BEFORE THE RESTART")
        tower.stop()
        tower.start()
        s.check("the agent is still there, and still held", until(agent) and agent()["id"] == me["id"], feed()["roster"])
        s.check("it finishes what it was doing, and reports it to the new tower", until(lambda: [m for m in from_it() if m["text"] == answer("work 6 across the restart")], 15), [m["text"] for m in from_it()][-3:])
        s.check("and what he said before the restart is given to it afterwards", until(lambda: arrived()[-1:] == ["SAID BEFORE THE RESTART"], 12), arrived())
        s.check("each thing he said reached it once", len(arrived()) == len(set(arrived())), arrived())

    with s.section("Ending it"):
        until(lambda: agent() and agent()["state"] != "working")
        s.check("he can end it, and it leaves the radio", call("End", {"agent": me["id"]})[1] == {} and until(lambda: agent() is None), feed()["roster"])
        s.check("one that has gone cannot be ended again", wire.refusal(call("End", {"agent": me["id"]})[1]))
        s.check("nothing of it is left running, a moment later", until(lambda: not running(said_file), 5))

    with s.section("Started with nothing to do yet, as the + on a team does"):
        before = len(arrived())
        s.must("it is there at once, having been told nothing", effect("New chat in shop", act={"kind": "launch", "team": os.path.realpath(project)}) == launching("shop", False) and until(agent) and len(arrived()) == before, (feed()["roster"], arrived()))
        fresh = agent()
        s.check("and it is waiting, not working", fresh["state"] not in ("working", "asking"), fresh)
        s.check("his first word reaches it as his own", effect("@" + fresh["callsign"].replace(" ", "") + " start with the tests") == sent(fresh["id"]) and until(lambda: arrived()[-1:] == ["start with the tests"]), arrived())
        until(lambda: agent() and agent()["state"] != "working")
        launched = tower.run("launch", "shop")
        held_now = lambda: [a for a in feed()["roster"] if a.get("held")]
        s.check("the command line starts one in a team he names", launched.returncode == 0 and until(lambda: len(held_now()) == 2), (launched.returncode, feed()["roster"]))
        for a in held_now():
            if a["id"] != fresh["id"]: call("End", {"agent": a["id"]})
        until(lambda: len(held_now()) == 1)
        s.check("it can be ended like any other", call("End", {"agent": fresh["id"]})[1] == {} and until(lambda: agent() is None), feed()["roster"])

    with s.section("A new team, made from the phone"):
        os.makedirs(os.path.join(home, "work", "garden"))
        top = call("Folders", {"under": ""})[1]
        names = lambda listed: [f["name"] for f in (listed or {}).get("folders", [])]
        s.must("his home folder is listed, without the hidden folders", top and "work" in names(top) and not any(n.startswith(".") for n in names(top)) and top["shown"] == "~", top)
        s.check("each folder comes with its whole path, as the computer writes it", all(f["path"] == os.path.join(top["path"], f["name"]) for f in top["folders"]), top)
        inside = call("Folders", {"under": top["path"] + "/work"})[1]
        s.must("a folder inside it is walked into", inside and names(inside) == ["garden"] and inside["shown"] == "~/work" and inside["up"] == top["path"], inside)
        above = call("Folders", {"under": top["up"]})[1]
        whole = call("Folders", {"under": "/"})[1]
        s.check("he can go up from his home folder, to the top of the disk", above and os.path.basename(home) in names(above) and above["shown"] == above["path"] and whole and whole.get("up") is None and whole["folders"], (above, whole))
        s.check("a folder that is not there is refused", wire.refusal(call("Folders", {"under": "/no/such/place"})[1]) and wire.refusal(call("Project", {"name": "nowhere", "folder": "/no/such/place"})[1]))
        s.check("a team's name has to say something, and be short", wire.refusal(call("Project", {"name": "!!!", "folder": inside["path"]})[1]) and wire.refusal(call("Project", {"name": "a" * 25, "folder": inside["path"]})[1]))
        groups_of = lambda group: [a for a in feed()["roster"] if a["group"] == group]
        made = call("Project", {"name": "Garden", "folder": inside["path"] + "/garden"})[1]
        s.check("a new team is made in the folder he chose, and its first agent is there with nothing to do", made and made.get("team") == "garden" and until(lambda: groups_of("garden")), (made, feed()["roster"]))
        more = call("Project", {"name": "garden", "folder": inside["path"] + "/garden"})[1]
        s.check("asked again for the same folder, another agent joins the team", more and not wire.refusal(more) and until(lambda: len(groups_of("garden")) == 2), (more, feed()["roster"]))
        made = call("Project", {"name": "Orchard Two", "folder": inside["path"], "make": True})[1]
        s.check("a new folder is made inside the one he chose, called exactly as he wrote the name", made and not wire.refusal(made) and os.path.isdir(os.path.join(home, "work", "Orchard Two")) and made.get("team") == "orchard two", made)
        s.check("a name that is not one folder's name is refused for a new folder", all(wire.refusal(call("Project", {"name": bad, "folder": inside["path"], "make": True})[1]) for bad in ("a/b", ".hidden", "..")))
        s.check("a name another folder already has is refused", wire.refusal(call("Project", {"name": "garden", "folder": inside["path"]})[1]))
        made = call("Project", {"name": "hay store", "folder": hay})[1]
        s.check("a team can work in any folder on the computer, and is called as a callsign is written", made and made.get("team") == "hay store" and until(lambda: groups_of("hay store")), (made, feed()["roster"]))
        # a team is its folder: another folder of the same name is a team of its own, called apart from the first
        other = os.path.join(home, "other", "garden")
        os.makedirs(other, exist_ok=True)
        here_ = call("Folders", {"under": inside["path"] + "/garden"})[1]
        there_ = call("Folders", {"under": other})[1]
        s.must("a folder says which team works in it, and what one would be called in a folder that has none", here_ and here_.get("team") == "garden" and here_.get("has_team") and there_ and there_.get("team") == "other garden" and not there_.get("has_team"), (here_, there_))
        made = call("Project", {"name": there_["team"], "folder": other})[1]
        groups = lambda: sorted({a["group"] for a in feed()["roster"]})
        s.must("two folders of the same name are two teams, each with its own agents", made and made.get("team") == "other garden" and until(lambda: "other garden" in groups()) and len(groups_of("garden")) == 2, (made, groups()))
        renamed = call("RenameTeam", {"team": made["id"], "to": "Back Garden"})[1]
        s.check("a team he renames keeps its agents, under the new name", renamed and renamed.get("team") == "back garden" and until(lambda: "back garden" in groups() and "other garden" not in groups()) and len(groups_of("back garden")) == 1, (renamed, groups()))
        joined = call("Project", {"name": "anything", "folder": other})[1]
        s.check("and its folder is still its folder: another agent there joins it", joined and joined.get("team") == "back garden" and until(lambda: len(groups_of("back garden")) == 2), (joined, groups()))
        before = groups()
        taken = call("RenameTeam", {"team": made["id"], "to": "garden"})[1]
        # which refusal it is waits for typed errors (M18): told, with words for him, and nothing renamed
        s.check("a name another team has is refused, and nothing is renamed", wire.refusal(taken) == "told" and wire.reason(taken) and groups() == before, (taken, groups()))

    with s.section("A new project in the projects folder: made from the phone, or a repo he names cloned for it"):
        projects = os.path.join(home, "airband")
        recent = tower.http("GET", wire.path("Recent"), radio="held")[1] or {}
        s.must("the folders a new agent can start in come with the projects folder, there or not", recent.get("projects") == os.path.join(os.path.realpath(home), "airband") or recent.get("projects") == projects, recent)
        s.check("as he reads it", recent.get("projects_shown") == "~/airband", recent)
        made = call("Project", {"name": "attic", "folder": recent["projects"], "make": True})[1]
        s.check("a new folder in it is made from the phone, the projects folder first, and its team gets an agent", made and made.get("team") == "attic" and os.path.isdir(os.path.join(projects, "attic")) and until(lambda: groups_of("attic")), (made, feed()["roster"]))
        # a repo of one commit, served from a bare copy on this disk: no network
        work_repo, bare = s.folder("repos", "orchard-work"), os.path.join(s.folder("repos"), "orchard.git")
        for args in (["init", "-q"], ["commit", "-q", "--allow-empty", "-m", "first"]):
            subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", *args], cwd=work_repo, check=True)
        subprocess.run(["git", "clone", "-q", "--bare", work_repo, bare], check=True)
        # what reads his words, stood in for: its typed answer for "clone <repo> and say hello", the repo and the task after "and"
        new = {"tool": None, "tool_said": None, "project": None, "project_said": None, "model": [], "model_said": None, "effort": [], "effort_said": None, "task": "say hello", "repo": "file://" + bare, "name": None}
        reads = json.dumps({"to": [], "all": False, "sure": True, "new": new})
        tower.write_config(summarizer={"kind": "command", "offer": "own", "argv": [sys.executable, "-c", "import sys; sys.stdin.read(); print(sys.argv[1])", reads]})
        clone = os.path.join(projects, "orchard")
        # asked until the tower has read its new settings: before that nothing reads his words, and nothing starts
        told = until(lambda: (lambda r: r if (r.get("effect") or {}).get("effect") == "launching" else None)(say("clone the orchard and say hello")[1]), 20) or {}
        s.check("a repo he names is cloned into the projects folder by the tower, and an agent starts inside it with the work he said",
                told.get("effect") == launching("orchard", True) and os.path.isdir(os.path.join(clone, ".git")) and until(lambda: len(groups_of("orchard")) == 1), (told, [a["callsign"] for a in feed()["roster"]]))
        s.check("its team is the clone's folder", until(lambda: any(a.get("team") == os.path.realpath(clone) for a in groups_of("orchard"))), groups_of("orchard"))
        new["repo"] = "file://" + os.path.join(home, "no-such-repo.git")
        tower.write_config(summarizer={"kind": "command", "offer": "own", "argv": [sys.executable, "-c", "import sys; sys.stdin.read(); print(sys.argv[1])", json.dumps({"to": [], "all": False, "sure": True, "new": new})]})
        told = until(lambda: (lambda r: r if "couldn't clone" in r.get("say", "") else None)(say("clone that and say hello")[1]), 20) or {}
        s.check("one that cannot be cloned is told in a sentence, nothing is left of it, and nothing starts",
                told.get("say") == "I couldn't clone no-such-repo. Check the address, and that this computer can sign in to it." and not os.path.exists(os.path.join(projects, "no-such-repo")) and not groups_of("no such repo"), told)
        # what reads his words, stood in for: its typed answer reading them as for two agents he did not call on together
        tower.write_config(summarizer={"kind": "command", "offer": "own", "argv": [sys.executable, "-c", "import sys; sys.stdin.read(); print(sys.argv[1])", json.dumps({"to": [1, 2], "all": False, "sure": True, "outright": False, "new": None})]})
        held = until(lambda: (lambda r: r if r.get("ask_all") else None)(say("keep those under the garden")[1]), 20) or {}
        s.check("words read as for several agents he did not call on together go to none of them: he is asked, all of them or which one",
                held.get("ask_all") is True and len(held.get("ask", [])) == 2 and held.get("question") and not held.get("effect") and held.get("say") == "Send to all 2, or which one?", held)
        # its typed answer not sure who his words are for, with nothing in them pointing away from the agent that wrote to him last
        unsure = {"to": [], "all": False, "sure": False, "outright": False, "not_for_marked": False, "new": None}
        tower.write_config(summarizer={"kind": "command", "offer": "own", "argv": [sys.executable, "-c", "import sys; sys.stdin.read(); print(sys.argv[1])", json.dumps(unsure)]})
        attic = (groups_of("attic") or [{}])[0].get("id")
        # asked until the tower has read its new settings: the stand-in before read his words as for two agents
        asked = until(lambda: (lambda r: r if r.get("question") and not r.get("ask_all") else None)(say("sounds good, carry on")[1]), 20) or {}
        s.check("not sure who his words are for, from a phone that does not say what he began them after: he is asked", asked.get("question") and not asked.get("effect"), asked)
        leaned = say("sounds good, carry on", began_after={"message": "not-in-this-chat", "agent": attic})[1]
        s.check("the same words begun after an agent's message go to that agent, with nothing asked", attic and leaned.get("effect") == sent(attic) and not leaned.get("ask") and not leaned.get("question"), leaned)
        # said in another team's room: the agent he began after is not that team's, and only that team's agent can be meant
        orchard = groups_of("orchard")
        roomed = say("sounds good, carry on", scope=(orchard or [{}])[0].get("team"), began_after={"message": "not-in-this-chat", "agent": attic})[1]
        meant = (roomed.get("effect") or {}).get("to") or roomed.get("ask") or []
        s.check("the same words said in another team's room are for that team's agents alone, never the one he began after outside it",
                orchard and meant and set(meant) <= {a["id"] for a in orchard}, (roomed, [a["id"] for a in orchard]))
        tower.write_config(summarizer={"kind": "none"})
        for a in [a for a in feed()["roster"] if a.get("held") and a["group"] in ("attic", "orchard")]:
            call("End", {"agent": a["id"]})

    with s.section("An agent that speaks the Agent Client Protocol"):
        noted = lambda: open(acp_notes).read().split("\n")[:-1] if os.path.exists(acp_notes) else []
        one = lambda: next((a for a in feed()["roster"] if a.get("harness") == "stand-acp"), None)
        from_acp = lambda: [m for m in feed()["messages"] if one() and m.get("agent") == one()["id"]]
        # it is told ready when its session is open: by the time the answer comes, the agent has been asked for one
        s.must("he is told it is ready only once it has opened its session", effect("New chat in shop", act={"kind": "launch", "team": os.path.realpath(project), "tool": "stand-acp"}) == launching("shop", False) and noted() == ["new"], noted())
        acp = one()
        # its session shows in its tool's own server too, as a real one's does: the driver reports for it, and nothing else
        Fake.sessions = [{"id": "ses-stand-in", "time": {"created": int(time.time() * 1000), "updated": int(time.time() * 1000)}, "location": {"directory": project}}]
        listed = Fake.listed
        until(lambda: Fake.listed >= listed + 2)
        s.check("a session the tower runs is not put on the radio a second time by the watcher of its tool's server", not [a for a in feed()["roster"] if a.get("harness") == "opencode"], feed()["roster"])
        Fake.sessions = []
        s.check("it is on the radio, held, waiting, and says what it runs on", acp and acp.get("held") and acp["state"] not in ("working", "asking") and until(lambda: (one().get("model"), one().get("effort")) == ("stand-in-1", "low")), one())
        at = "@" + acp["callsign"].replace(" ", "") + " "
        s.check("his words are its prompt, and what it writes is what it said", effect(at + "say the shelves are stocked") == sent(acp["id"]) and until(lambda: [m for m in from_acp() if m["text"] == "the shelves are stocked"]), [m["text"] for m in from_acp()])
        say(at + "nothing")
        s.check("a turn that ends with nothing said leaves it waiting, not working for ever", until(lambda: "prompt nothing" in noted()) and until(lambda: one()["state"] != "working", 5), one())
        say(at + "fail")
        s.check("a turn that fails is told to him as one, in the agent's own words", until(lambda: [m for m in from_acp() if m.get("note") == "turn-failed" and m["text"].endswith("the model refused the request")], 8) and one()["state"] != "working", [m["text"] for m in from_acp()])
        def read(text):
            return any(m.get("his") and m["text"] == text and m.get("seen") for m in feed()["messages"])
        say(at + "busy")
        s.must("a busy executor is tried again", until(lambda: noted().count("prompt busy") >= 2), noted())
        say(at + "say AFTER BUSY")
        s.check("a rejected prompt stays unread and later words wait", not read("busy") and "prompt say AFTER BUSY" not in noted(), noted())
        queued = next(m["id"] for m in feed()["messages"] if m.get("his") and m["text"] == "say AFTER BUSY")
        s.must("Send now preserves the earlier rejected prompt", call("Stop", {"agent": acp["id"], "queued": queued})[1] == {}
               and until(lambda: noted().count("prompt busy") >= 11, 50), noted())
        open(acp_notes + ".ready", "w").close()
        s.must("both turns arrive when the executor is ready", until(lambda: any(m["text"] == "AFTER BUSY" for m in from_acp())), noted())
        os.remove(acp_notes + ".ready")
        s.check("read only on acceptance, once each, in order", read("busy") and read("say AFTER BUSY")
                and [m["text"] for m in from_acp() if m["text"] in ("accepted once ready", "AFTER BUSY")] == ["accepted once ready", "AFTER BUSY"], noted())
        say(at + "began then failed")
        s.must("a busy error after a tool call is a failure, not a reason to replay work", until(lambda: any(m.get("note") == "turn-failed" and "previous input" in m["text"] for m in from_acp()), 6), noted())
        s.check("work confirms it took the prompt", read("began then failed") and noted().count("prompt began then failed") == 1, noted())
        say(at + "work 30")
        until(lambda: one()["state"] == "working")
        say(at + "say AFTER THE STOP")
        s.check("it can be stopped, and what he said meanwhile is then its next prompt", call("Stop", {"agent": acp["id"]})[1] == {} and until(lambda: [m for m in from_acp() if m["text"] == "AFTER THE STOP"], 8), (noted(), [m["text"] for m in from_acp()]))
        # A real restart with both queues full. The ACP stand-in echoes "say" prompts
        # and finishes peer requests silently. An answer on any peer task is a mix-up.
        sender = "burst-sender"
        folder = s.folder("code", "sender")
        command = [sys.executable, AGENT, "deliver", BIN, sender, folder, os.path.join(got, "replies")]
        registered = tower.run("report", "--id", sender, "--harness", "script", "--cwd", folder,
                               "--deliver-command", json.dumps(command), "checkin")
        s.must("a peer checks in for the burst", registered.returncode == 0, registered.stderr)
        say(at + "work 90")
        s.must("the earlier turn has started", until(lambda: "prompt work 90" in noted(), 8))
        tasks = []
        requests = [f"peer_request_{i}" for i in range(3)]
        for request in requests:
            r = tower.run("send", "held/" + acp["callsign"], request, "--json", "--thread", os.urandom(8).hex(),
                          env={"AIRBAND_AGENT_ID": sender})
            s.must("a peer request waits", r.returncode == 0, r.stderr)
            tasks.append(json.loads(r.stdout.splitlines()[-1])["id"])
        phone = [f"say burst_{i:02d}" for i in range(16)]
        for line in phone:
            say(at + line)
        tower.restart()
        waiting = {m["text"]: m["id"] for m in feed()["messages"] if m.get("his") and m.get("queued")}
        s.must("the phone queue survived a restart", all(line in waiting for line in phone))
        s.must("Send now interrupts the earlier turn", call("Stop", {"agent": acp["id"], "queued": waiting[phone[0]]})[1] == {})
        s.must("the last peer request reaches the holder", until(lambda: requests[-1] in noted(), 20))
        prompts = "\n".join(noted())
        positions = [prompts.index(line) for line in phone + requests if line in prompts]
        s.check("the holder got the phone burst and then all peers, once each, in order",
                all(prompts.count(line) == 1 for line in phone + requests) and positions == sorted(positions))
        s.check("all phone messages were taken", until(lambda: {m["text"] for m in feed()["messages"]
                if m.get("his") and m.get("seen")}.issuperset(phone), 10))
        for task in tasks:
            r = tower.run("task", task, "--json", "--wait", env={"AIRBAND_AGENT_ID": sender})
            result = json.loads(r.stdout.splitlines()[-1])
            s.check("a peer task ends without taking the phone reply", result["state"] == "TASK_STATE_COMPLETED" and not result.get("reply"))
        tower.run("report", "--id", sender, "--harness", "script", "--cwd", folder, "signoff")
        say(at + "ask")
        card = until(lambda: [m for m in feed()["messages"] if m.get("permission") and m.get("open")], 8)
        s.must("its request for leave is put to him", card, feed()["messages"][-3:])
        # a tool with no row in the catalogue: its own title with what it was given as short rows, never as JSON,
        # nothing guessed; the call itself goes with it typed, for the radio to draw
        s.check("as its own title with what it was given", (tower.leave(card[0]["id"]) or {}).get("what") == "deploy the shop with command: make deploy"
                and card[0].get("call") == {"tool": "Deploy the shop", "input": {"command": "make deploy"}} and card[0]["options"] == ["Allow", "Deny"], (card, tower.leave(card[0]["id"])))
        s.check("Allow is his yes", effect("Allow", re=card[0]["id"], act={"kind": "verdict", "allow": True}) == {"effect": "leave", "allow": True})
        s.check("his yes picks the agent's own choice for this once, never the one for always", until(lambda: "answer this-once" in noted(), 8), noted())
        until(lambda: one()["state"] != "working")
        say(at + "ask")
        card = until(lambda: [m for m in feed()["messages"] if m.get("permission") and m.get("open")], 8)
        s.must("a second request is put to him", card)
        say("Deny", re=card[0]["id"], act={"kind": "verdict", "allow": False})
        s.check("and his no picks its refusal", until(lambda: "answer not-now" in noted(), 8), noted())
        until(lambda: one()["state"] != "working")
        # its settings, from his phone: what the agent itself lists, changed live and seen back
        settings = lambda: tower.http("GET", wire.path("Settings") + "?agent=" + acp["id"], radio="held")[1] or {}
        put = lambda setting, value, **more: tower.http("PUT", wire.path("SetSetting"), {"agent": acp["id"], "setting": setting, "value": value, **more}, radio="held")[1]
        of = lambda all, role: next((x for x in all.get("settings", []) if x["role"] == role), None)
        now = settings()
        s.must("its settings are what it lists, each changed live", of(now, "model") and of(now, "model")["now"] == "stand-in-1" and of(now, "model")["changes"] == {"kind": "live"} and [c["id"] for c in of(now, "access")["choices"]] == ["build", "plan", "locked"], now)
        count = one().get("settings", 0)
        changed = put("model", "stand-in-2")
        s.check("he changes its model, and the agent is set to it at once", of(changed, "model")["now"] == "stand-in-2" and until(lambda: "set model stand-in-2" in noted()), (changed, noted()))
        s.check("the roster says the model it now runs on, and that its settings changed", until(lambda: one().get("model") == "stand-in-2" and one().get("settings", 0) > count), one())
        s.check("a value it does not list is refused, and nothing is asked of it", wire.refusal(put("model", "stand-in-9")) == "bad_ask" and "set model stand-in-9" not in noted(), noted())
        s.check("one it lists and will not take is refused in words", wire.refusal(put("mode", "locked")) == "told" and of(settings(), "access")["now"] == "build", settings())
        put("model", "stand-in-1")
        # its holder goes (the computer was restarted): the next thing he says carries the same session on
        for pid in holder(acp["id"]): os.kill(int(pid), signal.SIGKILL)
        until(lambda: not holder(acp["id"]), 5)
        s.check("with its holder gone, his next words carry on the session it had, by the agent's own name for it", effect(at + "say back again") == sent(acp["id"]) and until(lambda: "load ses-stand-in" in noted() and [m for m in from_acp() if m["text"] == "back again"], 10), noted())
        s.check("it can be ended, and its program ends with it", call("End", {"agent": acp["id"]})[1] == {} and until(lambda: one() is None) and until(lambda: not running(acp_notes), 8), feed()["roster"])

    with s.section("The model and effort of an agent that lists its own"):
        mark = len(noted())
        since = lambda: noted()[mark:]
        s.must("the phone names a model and an effort by the agent's own ids for them, and the agent is set to them before it is given its work",
               effect("New chat in shop", act={"kind": "launch", "team": os.path.realpath(project), "tool": "stand-acp", "model": "stand-in-2", "effort": "mid", "task": "say on two"}) == launching("shop", True, model="stand-in-2", effort="mid")
               and until(lambda: since()[:4] == ["new", "set model stand-in-2", "set effort mid", "prompt say on two"]), since())
        s.check("it says what it now runs on, and how hard it thinks", until(lambda: one() and (one().get("model"), one().get("effort")) == ("stand-in-2", "mid")), one())
        second = one()
        for pid in holder(second["id"]): os.kill(int(pid), signal.SIGKILL)
        until(lambda: not holder(second["id"]), 5)
        mark = len(noted())
        s.check("carried on, it is set to them again", effect("@" + second["callsign"].replace(" ", "") + " say still two") == sent(second["id"]) and until(lambda: since()[:4] == ["load ses-stand-in", "set model stand-in-2", "set effort mid", "prompt say still two"], 10), since())
        # archived, one airband runs is ended, and still listed for him, put away; while it is working it is not put
        # away, so its turn is let finish first
        until(lambda: one()["state"] != "working", 8)
        s.check("archived, it is ended and stays listed as archived", call("Archive", {"agent": second["id"], "archived": True})[1] == {} and until(lambda: not holder(second["id"]), 8) and until(lambda: (one() or {}).get("archived") and not one().get("held"), 8), one())
        s.check("brought back once it has ended, it leaves the list", call("Archive", {"agent": second["id"], "archived": False})[1] == {} and until(lambda: one() is None), feed()["roster"])
        mark = len(noted())
        refused = effect("New chat in shop", act={"kind": "launch", "team": os.path.realpath(project), "tool": "stand-acp", "model": "stand-in-2", "effort": "max", "task": "say never"})
        s.check("an effort the model he named does not have starts nothing, and he is told what it can be",
                refused == {"effect": "not_launched", "why": {"kind": "not_offered", "setting": "effort", "asked": "max", "can_be": ["low", "mid"]}} and one() is None and "prompt say never" not in since(), (refused, since()))

    with s.section("A tool that is a server the tower watches (as OpenCode is)"):
        clock = lambda: int(time.time() * 1000)
        watched = lambda: next((a for a in feed()["roster"] if a.get("harness") == "opencode"), None)
        Fake.sessions = [{"id": "ses_watched", "time": {"created": clock(), "updated": clock()}, "location": {"directory": project}}]
        s.must("a session of its own that he opened is on the radio, with nothing installed", until(watched, 8), feed()["roster"])
        Fake.sessions[0]["time"].update(busy=clock(), updated=clock())
        s.check("it is working when the server says it is busy", until(lambda: watched()["state"] == "working", 8), watched())
        request = lambda n, command: {"id": f"per_{n}", "sessionID": "ses_watched", "action": "shell", "resources": [command], "save": [], "source": {"type": "tool", "messageID": "msg_1", "id": "call_1"}}
        leave = lambda: [m for m in feed()["messages"] if m.get("permission") and m.get("open") and m.get("agent") == "ses_watched"]
        Fake.pending["ses_watched"] = [request(1, "make deploy")]
        card = until(leave, 8)
        s.must("its request for leave is put to him", card, feed()["messages"][-3:])
        s.check("as the command itself", (tower.leave(card[0]["id"]) or {}).get("what") == "run `make deploy`", tower.leave(card[0]["id"]))
        say("Allow", re=card[0]["id"], act={"kind": "verdict", "allow": True})
        s.check("his yes is sent to the server as this once", until(lambda: ("per_1", {"decision": "once", "message": None}) in Fake.replies, 8), Fake.replies)
        Fake.pending["ses_watched"] = [request(2, "rm -rf build")]
        card = until(leave, 8)
        s.must("a second request is put to him", card)
        say("Deny", re=card[0]["id"], act={"kind": "verdict", "allow": False})
        s.check("his no is sent to the server as a refusal, with words for the agent", until(lambda: [b for i, b in Fake.replies if i == "per_2" and b["decision"] == "reject" and b["message"]], 8), Fake.replies)
        Fake.pending["ses_watched"] = [request(3, "git push")]
        s.must("a third request is put to him", until(leave, 8))
        Fake.pending["ses_watched"] = []
        s.check("one answered on the tool's own screen is taken back from the phone, and nothing is sent for it", until(lambda: not leave(), 10) and not [i for i, _ in Fake.replies if i == "per_3"], (leave(), Fake.replies))
        Fake.messages["ses_watched"] = [{"type": "assistant", "content": [{"type": "reasoning", "text": "thinking"}, {"type": "text", "text": "The shop is deployed."}]}]
        Fake.sessions[0]["time"].update(idle=clock(), updated=clock())
        s.check("what it says when it goes idle is its report", until(lambda: [m for m in feed()["messages"] if m.get("agent") == "ses_watched" and m["text"] == "The shop is deployed."], 8), [m["text"] for m in feed()["messages"]][-3:])
        s.check("his words go into that session through the server, as his own turn", effect("@" + watched()["callsign"].replace(" ", "") + " now the tests") == sent("ses_watched") and until(lambda: ("ses_watched", "now the tests") in Fake.prompts, 8), Fake.prompts)
        Fake.sessions.append({"id": "ses_put_away", "time": {"created": clock(), "updated": clock(), "archived": clock()}, "location": {"directory": project}})
        Fake.sessions = [x for x in Fake.sessions if x["id"] != "ses_watched"]
        s.check("one that is gone from the server leaves the radio, and one put away never joins it", until(lambda: watched() is None, 8), feed()["roster"])
        s.check("every call to the server carried its password", Fake.unauthorised == 0, Fake.unauthorised)
        _, told = say("New chat in shop", act={"kind": "launch", "team": os.path.realpath(project), "tool": "broken"})
        # what the program said can be its own words, which are never read to him: he is told it did not start
        s.check("one that cannot start is not announced: he is told it did not start, never in the program's own words",
                told.get("effect") == {"effect": "not_launched", "why": {"kind": "did_not_start"}} and "you are not signed in" not in told.get("say", "")
                and not [a for a in feed()["roster"] if a.get("harness") == "broken"], told)
        s.check("a tool this computer cannot start is refused, and nothing is started",
                effect("New chat in shop", act={"kind": "launch", "team": os.path.realpath(project), "tool": "nothing"}) == {"effect": "not_launched", "why": {"kind": "nothing_starts"}} and not [a for a in feed()["roster"] if a.get("harness") == "nothing"])
