#!/usr/bin/env python3
"""Rewind and fork through the radio routes of a real tower with an isolated native transcript."""
import json
import pathlib
import sys
import uuid

from harness import Suite, until
import wire


with Suite("history") as suite:
    project = pathlib.Path(suite.folder("workspace"))
    document = project / "document.txt"
    document.write_bytes(b"workspace contents")
    launcher = {
        "harness": "claude-code",
        "argv": [sys.executable, "-c", "import sys; sys.stdin.read()"],
        "held": {"by": "lines", "fresh": [], "resume": [], "line": "{text}"},
    }
    tower = suite.tower(station="history", launcher="fixture", launchers={"fixture": launcher})
    for variable in ("AIRBAND_HELD", "AIRBAND_HELD_ID", "AIRBAND_INTERNAL"):
        tower.env.pop(variable, None)
    tower.write_config(port=wire.free_port())
    tower.start()

    def post(route, body):
        return tower.http("POST", wire.path(route), body)

    def get(route, query=""):
        return tower.http("GET", wire.path(route) + query)

    def roster():
        return get("Feed", "?since=0")[1]["roster"]

    status, made = post("Project", {"name": "workspace", "folder": str(project)})
    suite.must("the fixture team opens", status == 200, made)
    source = until(lambda: next((a["id"] for a in roster() if a.get("held")), None))
    suite.must("its initial session is held", source, made)
    created = {source}

    def end_agents():
        for ident in created:
            post("End", {"agent": ident})

    suite.on_end(end_agents)
    folder = pathlib.Path(tower.home, ".claude", "projects", "fixture")
    folder.mkdir(parents=True, exist_ok=True)
    ids = [str(uuid.uuid4()) for _ in range(4)]
    rows = [
        {"uuid": ident, "sessionId": source, "parentUuid": ids[i-1] if i else None,
         "type": "assistant" if i % 2 else "user", "message": {"stop_reason": "end_turn" if i % 2 else None,
         "content": [{"type": "text", "text": f"fixture {i}"}]}}
        for i, ident in enumerate(ids)
    ]
    original = folder / (source + ".jsonl")
    raw = "".join(json.dumps(row) + "\n" for row in rows)
    original.write_text(raw)
    status, history = get("ConversationHistory", "?agent=" + source)
    suite.must("the picker lists completed replies newest first", status == 200 and [p["id"] for p in history["points"]] == [ids[3], ids[1]], history)
    selection = {"agent": source, "revision": history["revision"], "point": ids[1]}
    suite.check("a stale revision is refused", post("ContinueFrom", {**selection, "action": "fork", "revision": "stale"})[0] != 200)
    for action in ["fork", "rewind"]:
        request = {**selection, "action": action}
        status, done = post("ContinueFrom", request)
        suite.must(action + " opens the continuation", status == 200, done)
        created.add(done["agent"])
        suite.check(action + " takes a repeated delivery only once", post("ContinueFrom", request) == (200, done))
        status, new = get("ConversationHistory", "?agent=" + done["agent"])
        suite.check(action + " keeps exactly the earlier reply", status == 200 and [p["preview"] for p in new["points"]] == ["fixture 1"], new)
        old = next(a for a in roster() if a["id"] == source)
        suite.check(action + " leaves the source in the requested state", bool(old.get("archived")) == (action == "rewind"))
        suite.check(action + " preserves both original transcript and workspace", original.read_text() == raw and document.read_bytes() == b"workspace contents")

    # A launcher without a native fork operation uses only the conversation the tower observed.
    capture = pathlib.Path(suite.folder("portable"), "received.txt")
    program = "import sys; f=open(sys.argv[1], 'a', buffering=1); [f.write(s) for s in sys.stdin]"
    custom = {**launcher, "harness": "custom-acp-fixture", "argv": [sys.executable, "-u", "-c", program, str(capture)]}
    portable = suite.tower("portable-tower", launcher="other", launchers={"other": custom})
    for variable in ("AIRBAND_HELD", "AIRBAND_HELD_ID", "AIRBAND_INTERNAL"):
        portable.env.pop(variable, None)
    portable.write_config(port=wire.free_port())
    portable.start()

    def call(method, route, body=None, query=""):
        return portable.http(method, wire.path(route) + query, body)

    status, opened = call("POST", "Project", {"name": "workspace", "folder": str(project)})
    suite.must("an unregistered harness starts", status == 200, opened)
    parent = until(lambda: next((a["id"] for a in portable.roster() if a.get("held")), None))
    portable_ids = {parent}
    suite.on_end(lambda: [call("POST", "End", {"agent": ident}) for ident in portable_ids])
    for reply in ["earlier portable reply", "later portable reply"]:
        result = portable.run("report", "--id", parent, "--harness", custom["harness"], "--cwd", str(project), "said", reply)
        suite.must("the custom agent reports " + reply, result.returncode == 0, result.stderr)
    status, history = call("GET", "ConversationHistory", query="?agent=" + parent)
    suite.must("portable history lists both replies", status == 200 and len(history["points"]) == 2, history)
    ask = {"agent": parent, "revision": history["revision"], "point": history["points"][1]["id"], "action": "rewind"}
    status, continued = call("POST", "ContinueFrom", ask)
    suite.must("a custom agent rewinds", status == 200, continued)
    child = continued["agent"]
    portable_ids.add(child)
    portable.restart()
    status, again = call("GET", "ConversationHistory", query="?agent=" + child)
    suite.must("the inherited cutoff survives a restart", status == 200 and [p["preview"] for p in again["points"]] == ["earlier portable reply"], again)
    suite.check("the branch waits for his next message", not capture.exists() or not capture.read_text())
    portable.utter("continue the portable test", to=[child])
    received = until(lambda: capture.read_text() if capture.exists() and "continue the portable test" in capture.read_text() else None)
    suite.check("the custom harness receives only the selected history with the next prompt", received and "earlier portable reply" in received and "later portable reply" not in received, received)

    # Agent Builder becomes the agent it made: allowed, an agent that works in a project carries the whole
    # conversation on in a session there, under its own name, and the builder's chat is archived.
    status, built = call("POST", "NewAgent", {})
    builder = ((built or {}).get("effect") or {}).get("agent")
    suite.must("New agent opens an Agent Builder chat airband holds", status == 200 and builder, built)
    portable_ids.add(builder)
    # started with a task, a session is on the radio once its tool reports in
    memory = pathlib.Path(portable.home, ".airband", "memory")
    result = portable.run("report", "--id", builder, "--harness", custom["harness"], "--cwd", str(memory), "said", "the inbox agent is ready to allow")
    suite.must("the builder says the agent is ready", result.returncode == 0, result.stderr)
    suite.must("the builder's chat is there", until(lambda: next((a for a in portable.roster() if a["id"] == builder), None)), portable.roster())
    agent_file = pathlib.Path(portable.home, ".airband", "memory", "agents", "inbox.md")
    agent_file.parent.mkdir(parents=True, exist_ok=True)
    agent_file.write_text(f'+++\nname = "inbox"\nsession = "{builder}"\nfolder = "{project}"\n+++\n## Purpose\nAnswer the inbox.\n')

    def approval():
        return next((m for m in portable.messages() if m.get("permission") and m.get("open") and '"inbox"' in m["text"]), None)

    card = until(approval, 40)
    suite.must("its file waits on the user's Allow", card, portable.messages()[-3:])
    suite.must("the open card on Home belongs to the builder chat", card.get("agent") == builder, card)
    portable.utter("Allow", re=card["id"], act={"kind": "verdict", "allow": True})
    moved = until(lambda: next((a for a in portable.roster() if a["id"] not in (builder, parent, child) and a.get("held") and "inbox" in json.dumps(a["callsign"])), None), 60)
    suite.must("the chat carries on in the project's folder under the agent's name", moved, portable.roster())
    portable_ids.add(moved["id"])
    suite.check("and the builder's own chat is archived", until(lambda: next((a for a in portable.roster() if a["id"] == builder and a.get("archived")), None)), portable.roster())
    portable.utter("first job for the inbox", to=[moved["id"]])
    received = until(lambda: capture.read_text() if "first job for the inbox" in capture.read_text() else None)
    suite.check("the agent is given the whole builder conversation with its first message", received and "the inbox agent is ready to allow" in received, received)

    agent_file.write_text(agent_file.read_text().replace("Answer the inbox.", "Answer and archive the inbox."))
    edit = until(approval, 40)
    suite.must("a prompt change asks in the new agent's chat", edit and edit["id"] != card["id"] and edit.get("agent") == moved["id"], edit)
    portable.utter("Deny", re=edit["id"], act={"kind": "verdict", "allow": False})
    suite.check("denying the edit settles that same card", until(lambda: any(m["id"] == edit["id"] and not m.get("open") for m in portable.messages())))
