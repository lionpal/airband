#!/usr/bin/env python3
"""Two of his computers, introduced by his phone, asking each other's agents (`airband.peer/1`): two towers of this
build in throwaway homes, a relay of this build between them, a stand-in radio doing the introduction, and
stand-in agents on `command` delivery (tools/stand_ins/agent.py).

    CARGO_TARGET_DIR=target/stand-ins cargo build --release -p airband-cli -p airband-relay --features airband-cli/stand-ins && CARGO_TARGET_DIR=target/stand-ins tools/e2e-peers.py
                                                         about a minute, no model calls

It covers: the introduction (a radio of the newest version, over the route a phone uses), a message sent with
`airband send` and its answer read with `airband task --wait`, an answer delivered back to the agent that asked,
the agents' cards (`airband peers`, this computer's first), an agent asking an agent on its own computer through
the MCP server (and a name two agents answer to sending nothing), a message for a team with no agent running (a card on the phone that names
who asked; he denies it, or the asker cancels it), a loop of agents stopped at the hop limit, a thread paused at
its limit, his off switch on either computer, a peer key that reaches no radio route, airband's MCP server put in
each coding tool's own settings in the throwaway home while it is on (and taken out exactly when off), agents
starting agents (his second switch: started at once with a line in his chat, no card; and `start_agent` through
the MCP server those settings name), files between agents (one sent with `send_to_agent`, kept in the task's own
folder there; one sent back with an answer by `attach_to_answer`; no more than eight and none too large; a secret
file refused without a reason, held on his card with one, which the other computer cannot answer, sent once he
allows it and kept for its owner alone, and asked again the next time), and that neither the
relay's stored bytes nor either tower's log has the words or the pair's secret. What each tower did is read from
its own page (`/v1/status`) and from the commands' JSON, never from its log. Never his real tower, phone or
`~/.airband`.
"""
import json, os, subprocess, sys, time
import wire
from harness import Suite, Radio, ask, until

wire.require_stand_ins()
AGENT = os.path.join(wire.ROOT, "tools", "stand_ins", "agent.py")
BIN = wire.BIN
PEER = wire.FACTS["peer"]
SECRET = os.urandom(32).hex()
# what a secret file an agent sends holds: never in a message, a log or the relay's bytes
SECRET_FILE = "stand-in-" + os.urandom(16).hex()
WORDS = "Package 0.9.19 with the zebra-kumquat notes, work 2"


def given(path):
    if not os.path.exists(path):
        return []
    with open(path) as f:
        return [json.loads(line) for line in f if line.strip()]


# what each coding tool's own settings hold before airband touches them, in each throwaway home: his own keys,
# and a server of his own beside where airband's goes
SEEDED = {
    ".claude.json": '{\n  "numStartups": 3,\n  "mcpServers": {\n    "his": {\n      "type": "stdio",\n      "command": "npx",\n      "args": [\n        "his-server"\n      ],\n      "env": {}\n    }\n  }\n}',
    ".codex/config.toml": '# his comment\nmodel = "x"\n\n[mcp_servers.his]\ncommand = "npx"\nargs = ["his-server"]\n',
    ".config/opencode/opencode.json": '{\n  "$schema": "https://opencode.ai/config.json",\n  "model": "x"\n}\n',
}
MARK = ["mcp", "--put-there-by-airband"]


def seed(tower):
    """Each coding tool's settings in a tower's throwaway home, as he has them, before it starts."""
    os.makedirs(os.path.join(tower.home, ".claude"), exist_ok=True)
    for name, text in SEEDED.items():
        path = os.path.join(tower.home, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write(text)


def read(tower, name):
    with open(os.path.join(tower.home, name)) as f:
        return f.read()


def servers(tower):
    """airband's entry in each tool's settings, as each holds it: (Claude Code, Codex's text, OpenCode)."""
    claude = json.loads(read(tower, ".claude.json")).get("mcpServers", {}).get("airband")
    opencode = json.loads(read(tower, ".config/opencode/opencode.json")).get("mcp", {}).get("servers", {}).get("airband")
    return claude, read(tower, ".codex/config.toml"), opencode


def registered(tower):
    claude, codex, opencode = servers(tower)
    return (claude == {"type": "stdio", "env": {}, "command": BIN, "args": MARK}
            and codex == SEEDED[".codex/config.toml"] + f'\n[mcp_servers.airband]\ncommand = {json.dumps(BIN)}\nargs = ["mcp", "--put-there-by-airband"]\n'
            and opencode == {"type": "local", "command": [BIN, *MARK]})


def settled(count, quiet=5, within=90):
    """Wait until a count has not changed for `quiet` seconds (at most `within`)."""
    end, last, since = time.time() + within, count(), time.time()
    while time.time() < end and time.time() - since < quiet:
        time.sleep(0.5)
        now = count()
        if now != last:
            last, since = now, time.time()


def as_seeded(tower):
    return all(read(tower, name) == text for name, text in SEEDED.items())


def mcp_session(tower, agent_id, calls):
    """Run airband's MCP server as the tower's Claude Code settings name it, as agent `agent_id`, and send it
    `calls` (method, params) after initialize: each answer's result, in order."""
    entry = json.loads(read(tower, ".claude.json"))["mcpServers"]["airband"]
    lines = [{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "e2e", "version": "1"}}}]
    lines += [{"jsonrpc": "2.0", "id": n + 1, "method": m, "params": p} for n, (m, p) in enumerate(calls)]
    r = subprocess.run([entry["command"], *entry["args"]], input="".join(json.dumps(l) + "\n" for l in lines), env={**tower.env, "AIRBAND_AGENT_ID": agent_id}, capture_output=True, text=True, timeout=120)
    answers = {a.get("id"): a for a in (json.loads(l) for l in r.stdout.splitlines() if l.strip())}
    return [answers.get(n, {}).get("result") for n in range(len(lines))]


def answer_of(text):
    """What the stand-in says back to `text` (agent.py's `answer`)."""
    return "Done: " + (text.strip().splitlines() or [""])[-1][:60]


with Suite("peers-e2e") as s:
    relay = s.relay().start()
    mac = s.tower("mac", station="mac", relay=relay.base)
    seed(mac)
    mac.start()
    started_got = os.path.join(s.work, "win-started.jsonl")
    # an agent started on his say-so is the stand-in, held by the tower, never a real coding tool
    win = s.tower("win", station="win", relay=relay.base, launcher="stand-in", launchers={
        "stand-in": {"argv": [sys.executable, AGENT, "held", BIN, "{id}", "{cwd}", started_got],
                     "held": {"by": "lines", "fresh": [], "resume": [], "line": '{"text":{text}}', "stop": '{"stop":"{id}"}'}}})
    seed(win)
    win.start()

    def agent(tower, ident, folder, mode="deliver", *more):
        """A stand-in agent checked in at `folder` (its team is the folder's), reached by a delivery command."""
        got = os.path.join(s.work, f"{tower.name}-{ident}.jsonl")
        command = [sys.executable, AGENT, mode, BIN, ident, folder, got, *more]
        r = tower.run("report", "--id", ident, "--harness", "script", "--cwd", folder, "--deliver-command", json.dumps(command), "checkin")
        s.must(f"{ident} checks in on {tower.name}", r.returncode == 0, r.stderr)
        return got

    def send(tower, sender, to, text, *more):
        """`airband send` as agent `sender` (its delivery id): the task, as the command printed it."""
        # a thread of its own unless it names one: a send made from here is not in the turn of what came before
        more = more if "--thread" in more else (*more, "--thread", os.urandom(8).hex())
        r = tower.run("send", to, text, "--json", *more, env={"AIRBAND_AGENT_ID": sender}, timeout=120)
        try:
            return json.loads(r.stdout.strip().splitlines()[-1])
        except (ValueError, IndexError):
            return {"error": r.stderr.strip()}

    def task(tower, ident, wait=False):
        r = tower.run("task", ident, "--json", *(["--wait"] if wait else []), timeout=120)
        try:
            return json.loads(r.stdout.strip().splitlines()[-1])
        except (ValueError, IndexError):
            return {"error": r.stderr.strip()}

    def tasks(tower):
        return (tower.status() or {}).get("peer_tasks", [])

    def task_on(tower, ident):
        return next((t for t in tasks(tower) if t["id"] == ident), None)

    def refused(t):
        return ((t or {}).get("note") or {}).get("refused")

    def peer_call(pairing, method, path, body, schema):
        """A request sealed with a pair's key, sent through the relay as one computer calls the other."""
        call = {"t": int(time.time() * 1000), "id": os.urandom(8).hex(), "method": method, "path": path, "body": body if body is not None else {}, "schema": schema, "presence": {"on_call": False, "showing_chat": False}}
        code, raw = ask("POST", relay.base + wire.relay_path("call", pairing.channel), pairing.seal("to_tower", json.dumps(call).encode()),
                        {"content-type": "application/octet-stream", "authorization": f"Bearer {pairing.radio_token}"}, 60)
        if code != 200 or not isinstance(raw, bytes):
            return code, raw
        answer = json.loads(pairing.open("to_radio", raw))
        return answer["status"], answer.get("body")

    shop, site, fwd, loop, empty = s.folder("mac", "shop"), s.folder("win", "site"), s.folder("win", "fwd"), s.folder("mac", "loop"), s.folder("win", "empty")
    m1 = agent(mac, "m1", shop)
    w1 = agent(win, "w1", site)

    with s.section("Off until he turns it on"):
        s.check("a fresh tower has messages between computers off", (mac.status() or {}).get("peers_on") is False and (win.status() or {}).get("peers_on") is False)
        code, body = mac.http("POST", wire.path("Peer"), {"change": "introduce", "secret": SECRET, "side": "a", "name": "win", "relay": relay.base})
        s.check("the phone cannot introduce a computer that has it off", wire.refusal(body) == "not_allowed" and not mac.status().get("peers"), (code, body))
        t = send(mac, "m1", "win/site", WORDS)
        s.check("an agent is told plainly that it is off", refused(t) == {"refused": "off"}, t)
        r = mac.run("send", "win/site", WORDS, env={"AIRBAND_AGENT_ID": "m1"})
        s.check("in the words he chose for it", r.stdout.strip().splitlines()[-1] == "Messages between computers are off. Turn them on in airband's Settings, under Experimental.", r.stdout)
        s.check("and nothing was delivered", not given(w1))
        time.sleep(1)
        # its server is there for sending him files whatever this says; nothing else of his is changed
        s.check("each coding tool has airband's server and nothing else of its settings changed", until(lambda: registered(mac) and registered(win), 30), servers(mac))
        _, off = mcp_session(mac, "m1", [("tools/list", {})])
        off_names = [t["name"] for t in (off or {}).get("tools", [])]
        s.check("while it is off, agents get only the way to send him files", off_names == ["send_to_user"], off_names)

    with s.section("He turns it on on his phone, and it introduces the two computers"):
        for tower in (mac, win):
            code, body = tower.http("POST", wire.path("Peer"), {"change": "switch", "on": True})
            s.must(f"{tower.name} takes his switch", code == 200 and tower.status().get("peers_on") is True, (code, body))
        for tower, side, other in ((mac, "a", "win"), (win, "b", "mac")):
            code, body = tower.http("POST", wire.path("Peer"), {"change": "introduce", "secret": SECRET, "side": side, "name": other, "relay": relay.base})
            s.must(f"{tower.name} takes the introduction from a radio of airband.radio/{wire.SCHEMA.split('/')[-1]}", code == 200, (code, body))
        served = lambda t: next(iter((t.status() or {}).get("peers", [])), {}).get("link") == {"state": "relay"}
        s.must("each serves the channel toward itself through the relay", until(lambda: served(mac) and served(win), 40), (mac.status() or {}).get("peers"))
        s.check("the pair is named alike on both, and the secret is in neither's settings file", mac.status()["peers"][0]["pair"] == win.status()["peers"][0]["pair"]
                and SECRET not in open(mac.config_path).read() and SECRET not in open(win.config_path).read())

    with s.section("His coding tools are told, so agents know they can ask"):
        s.must("airband's MCP server is put in each tool's own settings on both computers", until(lambda: registered(mac) and registered(win), 30), servers(mac))
        claude = json.loads(read(mac, ".claude.json"))
        s.check("beside his own server and settings", claude["numStartups"] == 3 and claude["mcpServers"]["his"]["command"] == "npx")
        init, listed = mcp_session(mac, "m1", [("tools/list", {})])
        names = [t["name"] for t in (listed or {}).get("tools", [])]
        s.check("the server the settings name answers, with words that say when to use it", "start_agent" in names and "send_to_agent" in names and "other computer" in (init or {}).get("instructions", ""), (init, names))

    with s.section("A peer's key opens nothing of a radio's"):
        toward_win = wire.Pairing.peer(SECRET, "b")
        for route in ("Utterance", "Settings", "Stop", "TakeOver", "UseAccount", "Project"):
            code, body = peer_call(toward_win, wire.FACTS["radio"]["routes"][route]["method"], wire.path(route, id="x"), {"text": "Allow", "re": "any"}, PEER["schema"])
            s.check(f"{route} is not_allowed to a peer", wire.refusal(body) == "not_allowed", (code, body))
        code, body = peer_call(toward_win, PEER["routes"]["Cards"]["method"], PEER["routes"]["Cards"]["path"], None, PEER["schema"])
        s.check("the agents' cards are its to read", code == 200 and body.get("computer") == "win" and len(body.get("agents", [])) == 1, (code, body))
        code, body = Radio(toward_win, relay.base, through_relay=True).http("POST", wire.path("Utterance"), {"text": "hello", "id": "u1"})
        s.check("nor does it reach a radio route as a radio would ask", wire.refusal(body) == "not_allowed", (code, body))
        # the key toward the other side is the other computer's: one does not open the other's channel
        s.check("each way of the pair has its own channel", wire.Pairing.peer(SECRET, "a").channel != toward_win.channel)

    with s.section("An agent asks an agent on the other computer"):
        listed = json.loads(mac.run("peers", "--json").stdout or "{}")
        s.check("airband peers lists this computer first, marked here, then the other computer's agents",
                [(c["name"], c.get("here", False)) for c in listed.get("computers", [])] == [("mac", True), ("win", False)] and len(listed["computers"][1].get("agents") or []) == 1, listed)
        sent = send(mac, "m1", "win/site", WORDS)
        s.must("it is answered at once with a task", sent.get("id") and sent.get("state") in ("TASK_STATE_SUBMITTED", "TASK_STATE_WORKING"), sent)
        s.must("the agent there is given it", until(lambda: given(w1), 20), given(w1))
        heard = given(w1)[0]
        s.check("with the words as sent, after a line that says another agent sent them", heard["line"] == WORDS and heard["heard"] != WORDS, heard)
        done = task(mac, sent["id"], wait=True)
        s.check("its answer comes back, and the task is completed", done.get("state") == "TASK_STATE_COMPLETED" and done.get("reply") == answer_of(WORDS), done)
        s.check("read by the agent that asked, it is not also delivered to it", not task_on(mac, sent["id"])["delivered_back"] and not given(m1))
        on_win = task_on(win, sent["id"])
        s.check("the other computer has the same task, with the hop", (on_win or {}).get("inbound") is True and on_win["note"]["hop"] == 1, on_win)
        lines = {m["id"] for m in mac.messages()} & {m["id"] for m in win.messages()}
        s.check("the message and its answer are a line in each computer's chat, under one id", {on_win["line"], on_win["reply_line"]} <= lines, (on_win, lines))
        asked_line = next((m for m in mac.messages() if m["id"] == on_win["line"]), {})
        s.check("the line says which conversation it is, and which agent here asked", asked_line.get("peer", {}).get("thread") == on_win["thread"] and asked_line["peer"].get("agent") == "m1", asked_line)
        # no model reads here: it is shown as written, marked so, and folded as any such line is; still nobody's to hear
        s.check("the line is the message as written, marked as read by no model, and wakes nobody", asked_line.get("kind") == "unjudged" and not asked_line.get("news") and not asked_line.get("long"), asked_line)
        answer_line = next((m for m in win.messages() if m["id"] == on_win["reply_line"]), {})
        s.check("the answer there is the agent's own, which its chat already has", answer_line.get("peer", {}).get("own_answer") is True, answer_line)
        for tower in (mac, win):
            code, body = tower.http("GET", wire.path("Thread", id=on_win["thread"]))
            said = [(t["from"]["computer"], t["to"]["computer"], t.get("answer", False), t["text"], t["state"]) for t in (body or {}).get("turns", [])] if code == 200 else body
            s.check(f"his phone reads the whole conversation from {tower.name}: who asked whom, in order, and done", said == [("mac", "win", False, WORDS, "done"), ("win", "mac", True, answer_of(WORDS), "done")], (code, said))
        code, body = mac.http("GET", wire.path("Thread", id="no-such-conversation"))
        s.check("one neither computer has is gone", wire.refusal(body) == "gone", (code, body))

        again = send(mac, "m1", "win/site", "Tag the release")
        s.must("a second is sent", again.get("id"), again)
        s.check("with nobody waiting on it, its answer is delivered to the agent that asked", until(lambda: given(m1), 30) and given(m1)[0]["line"] == answer_of("Tag the release"), given(m1))
        s.check("and the tower says so", until(lambda: (task_on(mac, again["id"]) or {}).get("delivered_back"), 10), task_on(mac, again["id"]))

    with s.section("Agents send each other files, sealed through the relay"):
        def tool(tower, agent_id, name, arguments):
            """One call of airband's MCP server as agent `agent_id`: (is it an error, its text)."""
            _, called = mcp_session(tower, agent_id, [("tools/call", {"name": name, "arguments": arguments})])
            return (called or {}).get("isError"), ((called or {}).get("content") or [{}])[0].get("text") or ""

        def paths_in(words):
            """The files a message says were saved on this computer, by their paths."""
            return [l[2:].split(" (")[0] for l in words.splitlines() if l.startswith("- ")]

        def transfers(tower, since):
            return [m for m in tower.messages() if m["id"] not in since and m.get("transfer")]

        NOTES = f"zebra-quince notes {os.urandom(4).hex()}\n"
        with open(os.path.join(shop, "notes.txt"), "w") as f:
            f.write(NOTES)
        before_mac, before_win, heard = {m["id"] for m in mac.messages()}, {m["id"] for m in win.messages()}, len(given(w1))
        error, text = tool(mac, "m1", "send_to_agent", {"to": "win/site", "text": "Read the notes", "files": ["notes.txt"]})
        sent = json.loads(text or "{}") if not error else {}
        s.must("send_to_agent with a file answers with a task", not error and sent.get("id"), text)
        s.must("the agent there is given it", until(lambda: len(given(w1)) > heard, 30), given(w1)[heard:])
        words = given(w1)[heard]["heard"]
        kept = paths_in(words)
        s.check("with the words, and the path of the file on that computer, in a folder of that task's own",
                "Read the notes" in words and len(kept) == 1 and kept[0].endswith(os.path.join("inbox", sent["id"], "notes.txt")), words)
        s.check("the file there is the file sent", kept and open(kept[0]).read() == NOTES)
        done = task(mac, sent["id"], wait=True)
        s.check("its answer ends the task", done.get("state") == "TASK_STATE_COMPLETED", done)
        line = next(iter(transfers(mac, before_mac)), {})
        went = line.get("transfer") or {}
        s.check("a line in his chat says who sent what to whom", (went.get("from", {}).get("computer"), went.get("to", {}).get("computer")) == ("mac", "win")
                and went.get("from", {}).get("agent") and went.get("count") == 1 and went.get("files") == [{"name": "notes.txt", "bytes": len(NOTES), "kind": "file"}], line)
        s.check("the same line on the other computer", any(m["id"] == line.get("id") for m in transfers(win, before_win)), transfers(win, before_win))

        # an agent that sends a file back with its answer, as attach_to_answer does
        reports = s.folder("win", "reports")
        REPORT = f"all {os.urandom(4).hex()} checks pass\n"
        with open(os.path.join(reports, "report.txt"), "w") as f:
            f.write(REPORT)
        w2 = agent(win, "w2", reports, "attach", "report.txt")
        before_mac = {m["id"] for m in mac.messages()}
        error, text = tool(mac, "m1", "send_to_agent", {"to": "win/reports", "text": "Run the checks and send the report"})
        asked = json.loads(text or "{}") if not error else {}
        s.must("a message to it is sent", asked.get("id"), text)
        s.check("it attaches the report to its answer", until(lambda: given(w2), 30) and (given(w2)[0].get("attached") or {}).get("isError") is False, given(w2))
        done = task(mac, asked["id"], wait=True)
        came = done.get("files") or []
        s.check("its answer comes back with the file, kept on this computer", done.get("state") == "TASK_STATE_COMPLETED" and len(came) == 1 and open(came[0]).read() == REPORT, done)
        back = next(iter(transfers(mac, before_mac)), {})
        s.check("and a line in his chat says it answered with it", (back.get("transfer") or {}).get("answer") is True and back["transfer"]["from"]["computer"] == "win"
                and [f["name"] for f in back["transfer"]["files"]] == ["report.txt"], back)
        win.run("report", "--id", "w2", "--harness", "script", "--cwd", reports, "signoff")

        # no more files than a message carries, and none larger than he can be sent
        for n in range(9):
            with open(os.path.join(shop, f"part{n}.txt"), "w") as f:
                f.write("x")
        heard = len(given(w1))
        error, text = tool(mac, "m1", "send_to_agent", {"to": "win/site", "text": "Too many", "files": [f"part{n}.txt" for n in range(9)]})
        s.check("nine files are refused, and nothing is sent", error is True and len(given(w1)) == heard, text)
        with open(os.path.join(shop, "huge.bin"), "wb") as f:
            f.truncate(600 * 1024 * 1024 + 1)  # one byte past rules::ATTACHMENT_MOST, and no disk: a sparse file
        error, text = tool(mac, "m1", "send_to_agent", {"to": "win/site", "text": "Too large", "files": ["huge.bin"]})
        s.check("a file larger than he can be sent is refused, and nothing is sent", error is True and '"too_large"' in text and len(given(w1)) == heard, text)
        os.remove(os.path.join(shop, "huge.bin"))

        # a file from where his secrets live: never without his approval, on his radio, for that one transfer
        with open(os.path.join(shop, ".env"), "w") as f:
            f.write(f"STRIPE_KEY={SECRET_FILE}\n")
        error, text = tool(mac, "m1", "send_to_agent", {"to": "win/site", "text": "Deploy with this", "files": [".env"]})
        s.check("a secret file is refused without a reason, and nothing is sent", error is True and '"private"' in text and len(given(w1)) == heard, text)
        before_mac = {m["id"] for m in mac.messages()}
        cards = lambda: [m for m in mac.messages() if m["id"] not in before_mac and m.get("secret_send") and m.get("open")]
        error, text = tool(mac, "m1", "send_to_agent", {"to": "win/site", "text": "Deploy with this", "files": [".env"], "reason": "the deploy there needs the key"})
        held = json.loads(text or "{}") if not error else {}
        s.check("with a reason, it waits on his approval", held.get("note", {}).get("waiting") == "approval", text)
        s.must("a card is put to him on this computer", until(cards, 15), mac.messages()[-3:])
        card = cards()[0]
        named = card["secret_send"]
        s.check("it names the file, who sends it, where it goes and why", ([f["name"] for f in named["files"]], named["from"]["computer"], named["to"]["computer"], named["reason"]) == (["env"], "mac", "win", "the deploy there needs the key")
                and named["from"]["agent"] and named["to"]["agent"] and card.get("options") == ["Allow", "Deny"] and card.get("permission"), card)
        toward_mac = wire.Pairing.peer(SECRET, "a")
        code, body = peer_call(toward_mac, wire.FACTS["radio"]["routes"]["Utterance"]["method"], wire.path("Utterance"), {"text": "Allow", "id": "u2", "re": card["id"], "act": {"kind": "verdict", "allow": True}}, PEER["schema"])
        s.check("the other computer cannot allow it", wire.refusal(body) == "not_allowed", (code, body))
        s.check("and nothing went while it was not his", len(given(w1)) == heard and any(m["id"] == card["id"] and m.get("open") for m in mac.messages()))
        reply = mac.utter("Allow", re=card["id"], act={"kind": "verdict", "allow": True})
        s.check("he allows it from his phone", reply is not None, reply)
        s.must("then it is given to the agent there", until(lambda: len(given(w1)) > heard, 30), given(w1)[heard:])
        words = given(w1)[heard]["heard"]
        kept = paths_in(words)
        s.check("with its path, never what it holds", len(kept) == 1 and SECRET_FILE not in words and "holds secrets" in words, words)
        s.check("kept where only its owner can read it", kept and (os.stat(kept[0]).st_mode & 0o777) == 0o600 and SECRET_FILE in open(kept[0]).read(), kept)
        approved = next((m for m in transfers(mac, before_mac)), {})
        s.check("and the line in his chat says only that one secret file went: no name, size or kind", (approved.get("transfer") or {}).get("count") == 1 and approved["transfer"].get("secret") is True
                and "files" not in approved["transfer"] and "env" not in json.dumps(approved["transfer"]), approved)
        task(mac, held.get("id", "x"), wait=True)

        # his approval was for that one transfer: the same file again asks him again
        before_mac, heard = {m["id"] for m in mac.messages()}, len(given(w1))
        error, text = tool(mac, "m1", "send_to_agent", {"to": "win/site", "text": "Again", "files": [".env"], "reason": "once more"})
        again = json.loads(text or "{}") if not error else {}
        s.check("sending it again waits on a new card", again.get("note", {}).get("waiting") == "approval" and until(cards, 15) and cards()[0]["secret_send"]["approval"] != card["secret_send"]["approval"], (text, cards()))
        mac.utter("Deny", re=cards()[0]["id"], act={"kind": "verdict", "allow": False})
        ended = task(mac, again.get("id", "x"), wait=True)
        s.check("denied, nothing goes", ended.get("state") == "TASK_STATE_REJECTED" and refused(ended) == {"refused": "not_approved"} and len(given(w1)) == heard, ended)
        os.remove(os.path.join(shop, ".env"))

        # files it marks secret itself, whatever they look like: refused without a reason, like one that is
        error, text = tool(mac, "m1", "send_to_agent", {"to": "win/site", "files": ["notes.txt"], "secret": True})
        s.check("files marked secret are refused without a reason, and nothing is sent", error is True and '"needs_reason"' in text and len(given(w1)) == heard, text)
        error, text = tool(mac, "m1", "send_to_agent", {"to": "win/site"})
        s.check("a message with neither words nor files is refused", error is True and len(given(w1)) == heard, text)

    with s.section("An agent asks an agent on its own computer"):
        m2 = agent(mac, "m2", s.folder("mac", "site"))
        _, listed = mcp_session(mac, "m1", [("tools/call", {"name": "list_agents", "arguments": {}})])
        listed = json.loads(((listed or {}).get("content") or [{}])[0].get("text") or "{}")
        here = next((c for c in listed.get("computers", []) if c.get("here")), {})
        s.check("list_agents lists this computer's agents, marked here, without the one asking", here.get("name") == "mac" and [a["agent"] for a in here.get("agents") or []] == ["m2"], listed)
        mine = here["agents"][0]["callsign"] if here.get("agents") else "?"
        _, called = mcp_session(mac, "m1", [("tools/call", {"name": "send_to_agent", "arguments": {"to": "site", "text": "Which site?"}})])
        said = json.loads(((called or {}).get("content") or [{}])[0].get("text") or "{}")
        theirs = next((a["callsign"] for c in listed.get("computers", []) if c["name"] == "win" for a in c.get("agents") or []), "?")
        s.check("a name an agent here and one on the other computer answer to sends nothing, and names both", (called or {}).get("isError") is True
                and sorted(refused(said).get("names", [])) == sorted([f"mac/{mine}", f"win/{theirs}"]) and not given(m2), (called, given(m2)))
        _, called = mcp_session(mac, "m1", [("tools/call", {"name": "send_to_agent", "arguments": {"to": f"mac/{mine}", "text": "Run the site checks"}})])
        sent = json.loads(((called or {}).get("content") or [{}])[0].get("text") or "{}")
        s.check("send_to_agent to an agent here answers with a task", (called or {}).get("isError") is False and sent.get("id"), called)
        s.check("and the agent here is given it, as from another agent", until(lambda: given(m2), 20) and given(m2)[0]["line"] == "Run the site checks", given(m2))
        done = task(mac, sent.get("id", "x"), wait=True)
        s.check("its answer comes back", done.get("state") == "TASK_STATE_COMPLETED" and done.get("reply") == answer_of("Run the site checks"), done)
        s.check("nothing of it went to the other computer", not any(t["id"] == sent.get("id") for t in tasks(win)))
        mac.run("report", "--id", "m2", "--harness", "script", "--cwd", s.folder("mac", "site"), "signoff")

    with s.section("A team with no agent running"):
        r = win.run("report", "--id", "gone", "--harness", "script", "--cwd", empty, "checkin")
        win.run("report", "--id", "gone", "--harness", "script", "--cwd", empty, "signoff")
        s.must("the team is there with nobody in it", r.returncode == 0 and until(lambda: not any(a.get("id") == "gone" for a in win.roster()), 10), win.roster())
        before = {m["id"] for m in win.messages()}
        cards = lambda: [m for m in win.messages() if m.get("permission") and m.get("open") and m["id"] not in before]
        asked = send(mac, "m1", "win/empty", "Start on the docs")
        s.check("the task waits on a card on his phone", asked.get("note", {}).get("waiting") == "start_card", asked)
        s.must("a card is put to him", until(cards, 15), win.messages()[-3:])
        card = cards()[0]
        s.check("it names the computer and the agent that asked, and only Allow or Deny", card.get("from") == "mac · shop one" and card.get("options") == ["Allow", "Deny"], card)
        reply = win.utter("Deny", re=card["id"], act={"kind": "verdict", "allow": False})
        s.check("he denies it from his phone", reply is not None, reply)
        ended = task(mac, asked["id"], wait=True)
        s.check("the task ends rejected, not started", ended.get("state") == "TASK_STATE_REJECTED" and refused(ended) == {"refused": "not_started"}, ended)

        before = {m["id"] for m in win.messages()}
        asked = send(mac, "m1", "win/empty", "Start on the tests")
        s.must("another card is put to him", until(cards, 15))
        card = cards()[0]
        r = mac.run("cancel", asked["id"], "--json")
        s.check("the agent that asked takes it back", r.returncode == 0 and json.loads(r.stdout).get("state") == "TASK_STATE_CANCELED", r.stdout + r.stderr)
        s.check("and the card on his phone closes", until(lambda: not any(m["id"] == card["id"] and m.get("open") for m in win.messages()), 10))

        before = {m["id"] for m in win.messages()}
        asked = send(mac, "m1", "win/empty", "Start on the changelog")
        s.must("a third card is put to him", until(cards, 15))
        reply = win.utter("Allow", re=cards()[0]["id"], act={"kind": "verdict", "allow": True})
        s.check("he allows it from his phone", reply is not None, reply)
        s.check("an agent is started there and given the message", until(lambda: any(g["heard"].strip().splitlines()[-1] == "Start on the changelog" for g in given(started_got)), 30), given(started_got))
        ended = task(mac, asked["id"], wait=True)
        s.check("its answer ends the task", ended.get("state") == "TASK_STATE_COMPLETED" and ended.get("reply") == answer_of("Start on the changelog"), ended)

    with s.section("He lets agents start agents"):
        s.check("off until he turns it on", (win.status() or {}).get("peers_start") is False)
        code, body = win.http("POST", wire.path("Peer"), {"change": "starts", "on": True})
        s.must("win takes his second switch", code == 200 and (win.status() or {}).get("peers_start") is True, (code, body))
        spare = s.folder("win", "spare")
        win.run("report", "--id", "gone2", "--harness", "script", "--cwd", spare, "checkin")
        win.run("report", "--id", "gone2", "--harness", "script", "--cwd", spare, "signoff")
        s.must("another team with nobody in it", until(lambda: not any(a.get("id") == "gone2" for a in win.roster()), 10))
        before = {m["id"] for m in win.messages()}
        asked = send(mac, "m1", "win/spare", "Start on the benchmarks")
        s.check("the task waits on nothing of his", asked.get("state") != "TASK_STATE_REJECTED" and not asked.get("note", {}).get("waiting"), asked)
        s.check("an agent is started there at once and given the message", until(lambda: any(g["heard"].strip().splitlines()[-1] == "Start on the benchmarks" for g in given(started_got)), 30), given(started_got))
        new = [m for m in win.messages() if m["id"] not in before]
        s.check("no card was put to him", not any(m.get("permission") for m in new), new)
        s.check("and a line in his chat says it started one, and for whom", any(m.get("from") == "mac · shop one" and m.get("text") == "Started an agent in spare for shop one on mac" for m in new), new)
        ended = task(mac, asked["id"], wait=True)
        s.check("its answer ends the task", ended.get("state") == "TASK_STATE_COMPLETED" and ended.get("reply") == answer_of("Start on the benchmarks"), ended)

        # start_agent, through the MCP server his Claude Code settings name, as agent m1 asks: a new agent in a team
        # that already has one running (the changelog's)
        before = {m["id"] for m in win.messages()}
        _, called = mcp_session(mac, "m1", [("tools/call", {"name": "start_agent", "arguments": {"computer": "win", "team": "empty", "text": "Write the release notes"}})])
        started = json.loads(((called or {}).get("content") or [{}])[0].get("text") or "{}")
        s.check("start_agent answers with a task", (called or {}).get("isError") is False and started.get("id"), called)
        s.check("and a new agent is started there with its first instruction", until(lambda: any(g["heard"].strip().splitlines()[-1] == "Write the release notes" for g in given(started_got)), 30), given(started_got))
        s.check("said in his chat, with no card", any(m.get("text") == "Started an agent in empty for shop one on mac" for m in win.messages() if m["id"] not in before) and not any(m.get("permission") for m in win.messages() if m["id"] not in before))
        code, body = win.http("POST", wire.path("Peer"), {"change": "starts", "on": False})
        s.check("he turns it off again", code == 200 and (win.status() or {}).get("peers_start") is False, (code, body))

    with s.section("A loop of agents is stopped at the hop limit"):
        fwd_got = agent(win, "w-fwd", fwd, "forward", "mac/loop")
        loop_got = agent(mac, "m-loop", loop, "forward", "win/fwd")
        first = send(mac, "m1", "win/fwd", "pass: this on")
        s.must("the first is sent at hop 1", first.get("note", {}).get("hop") == 1, first)
        stopped = lambda: next((g["sent"] for g in given(fwd_got) + given(loop_got) if refused(g.get("sent")) and refused(g["sent"]).get("refused") == "hop_limit"), None)
        s.must("one of them is refused at the limit", until(stopped, 60), (given(fwd_got), given(loop_got)))
        s.check(f"the refused one would have been hop {PEER['hop_most'] + 1}", refused(stopped()) == {"refused": "hop_limit", "hop": PEER["hop_most"] + 1}, stopped())
        hops = sorted(t["note"]["hop"] for t in tasks(win) + tasks(mac) if t["inbound"])
        s.check(f"no message past hop {PEER['hop_most']} reached either computer", hops and max(hops) <= PEER["hop_most"], hops)

    with s.section("A thread is paused at its limit"):
        thread = os.urandom(8).hex()
        results = [send(mac, "m1", "win/site", f"step {n}", "--thread", thread) for n in range(PEER["thread_most"] + 1)]
        s.check(f"{PEER['thread_most']} go through", all(r.get("state") != "TASK_STATE_REJECTED" for r in results[:-1]), [refused(r) for r in results[:-1]])
        s.check("the next is paused", refused(results[-1]) == {"refused": "paused", "why": "thread"}, results[-1])
        s.check("another thread is not held up by it", send(mac, "m1", "win/site", "a fresh thread").get("state") != "TASK_STATE_REJECTED")

    with s.section("His off switch"):
        # what earlier sections sent is done arriving first: an agent here may still be taking the last of it
        settled(lambda: len(given(w1)))
        r = win.run("peers", "off")
        s.must("he turns it off on one computer", r.returncode == 0, r.stderr)
        s.must("its page says so", until(lambda: (win.status() or {}).get("peers_on") is False, 10))
        s.check("and its channel closes", until(lambda: next(iter(win.status().get("peers", [])), {}).get("link") is None, 15), win.status().get("peers"))
        heard = len(given(w1))
        t = send(mac, "m1", "win/site", "anyone there?")
        s.check("nothing reaches it from the other computer", t.get("state") == "TASK_STATE_REJECTED" and len(given(w1)) == heard, (t, given(w1)[heard:]))
        t = send(win, "w1", "mac/shop", "and back?")
        s.check("and nothing goes out from it", refused(t) == {"refused": "off"}, t)
        s.check("airband's server stays in its coding tools for sending him files, and nothing else changed", registered(win), servers(win))
        s.check("while the other computer keeps it", registered(mac))
        win.run("peers", "on")
        s.must("back on", until(lambda: (win.status() or {}).get("peers_on") is True, 10))
        s.check("and its coding tools have airband's server again", until(lambda: registered(win), 30), servers(win))
        s.must("its channel opens again", until(lambda: next(iter(win.status().get("peers", [])), {}).get("link") == {"state": "relay"}, 40), win.status().get("peers"))
        t = send(mac, "m1", "win/site", "back again")
        s.check("messages go through again", t.get("state") != "TASK_STATE_REJECTED", t)

    with s.section("Nothing of his words, or the pair's secret, is written where it should not be"):
        def stored(folder):
            for root, _, files in os.walk(folder):
                for name in files:
                    with open(os.path.join(root, name), "rb") as f:
                        yield name, f.read()
        leaks = [n for n, b in stored(relay.data) if WORDS.encode() in b or SECRET.encode() in b or b"zebra-kumquat" in b or b"zebra-quince" in b or SECRET_FILE.encode() in b]
        s.check("the relay keeps sealed bytes only", not leaks, leaks)
        with open(relay.logfile, "rb") as f:
            said = f.read()
        s.check("and says nothing of them in its log", b"zebra-kumquat" not in said and SECRET.encode() not in said and b"Tag the release" not in said and SECRET_FILE.encode() not in said)
        for tower in (mac, win):
            with open(tower.logfile, errors="replace") as f:
                log = f.read()
            s.check(f"{tower.name}'s log has neither", "zebra-kumquat" not in log and SECRET not in log and "Tag the release" not in log and SECRET_FILE not in log)
            s.check(f"nor what the secret file holds, in {tower.name}'s chat", not any(SECRET_FILE in json.dumps(m) for m in tower.messages()))
