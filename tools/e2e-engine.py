#!/usr/bin/env python3
"""End to end, for the engine and questions put to the user on purpose (docs/design/agents.md): a real tower, a
throwaway home, stand-in agents (tools/stand_ins/agent.py), and the tools an agent calls (`airband mcp`).

    tools/e2e-engine.py

An agent's file written into memory waits on the user's card and runs only once allowed; a trigger runs by
itself at its time, gives the agent its charter, its words and what its gate printed, and ends with the agent's
turn as an event; a gate that finds nothing wakes nobody; an event wakes the agent waiting on its topic, started
afresh in a session of its own; a changed file waits on the user again; all of it outlives a restart; memory is
searched; an agent whose session has ended is carried on, held; and a question an agent puts to the user comes
back to it with the answer, kept.
"""
import datetime, json, os, subprocess, sys

import wire
from harness import BIN, Suite, until
from stand_ins.agent import given

HERE = os.path.dirname(os.path.abspath(__file__))
AGENT = os.path.join(HERE, "stand_ins", "agent.py")


def mcp(tower, agent, *calls):
    """`airband mcp` as the agent `agent` runs it: each call a (tool, arguments); what each answered, as
    (is_error, the text, read as JSON when it is)."""
    lines = [{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}}, {"jsonrpc": "2.0", "id": 1, "method": "tools/list"}]
    lines += [{"jsonrpc": "2.0", "id": i + 2, "method": "tools/call", "params": {"name": name, "arguments": args}} for i, (name, args) in enumerate(calls)]
    r = tower.run("mcp", env={"AIRBAND_AGENT_ID": agent}, input="".join(json.dumps(l) + "\n" for l in lines))
    out = {}
    for line in r.stdout.splitlines():
        m = json.loads(line)
        out[m["id"]] = m.get("result")
    answers = []
    for i in range(len(calls)):
        res = out.get(i + 2) or {}
        text = (res.get("content") or [{}])[0].get("text", "")
        try:
            text = json.loads(text)
        except ValueError:
            pass
        answers.append((res.get("isError"), text))
    return [t["name"] for t in (out.get(1) or {}).get("tools", [])], answers


def card(tower, words):
    """The newest line in the chat that offers answers and has these words in it."""
    return next((m for m in reversed(tower.messages()) if m.get("options") and words in json.dumps(m)), None)


def whole(tower, line):
    """All of a line, as the phone fetches it when the user opens it."""
    return (tower.http("GET", wire.path("Message", id=line["id"]))[1] or {}).get("text", "")


def engine(tower):
    r = tower.run("engine", "--json")
    return json.loads(r.stdout) if r.returncode == 0 else {}


def agent(tower, name):
    return next((a for a in engine(tower).get("agents", []) if a["name"] == name), {})


def runs_of(tower, name):
    return [r for t in agent(tower, name).get("triggers", []) for r in t.get("runs", [])]


def write(tower, path, text):
    """A file into memory, as an agent writes it with its own tools."""
    full = os.path.join(tower.home, ".airband", "memory", path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "w") as f:
        f.write(text)


def allow(s, tower, name, what):
    c = until(lambda: card(tower, f'"{name}"'))
    s.must(f"a card asks the user about {what}", c is not None, engine(tower))
    tower.utter("Allow", re=c["id"], act={"kind": "verdict", "allow": True})
    s.must(f"the user's Allow lets {name} run", until(lambda: agent(tower, name).get("state") == "here"), agent(tower, name))
    return c


def soon(seconds):
    return (datetime.datetime.now().astimezone() + datetime.timedelta(seconds=seconds)).replace(microsecond=0).isoformat()


with Suite("engine") as s:
    shop, got, carried = s.folder("code", "shop"), os.path.join(s.work, "got"), os.path.join(s.work, "carried")
    subprocess.run(["git", "init", "-q", shop], check=True)
    tower = s.tower(station="eng", launcher="stand-in", launchers={
        "stand-in": {"harness": "stand-in", "argv": [sys.executable, AGENT, "held", BIN, "{id}", "{cwd}", carried],
                     "held": {"by": "lines", "fresh": [], "resume": [], "line": '{"text":{text}}', "stop": '{"stop":"{id}"}'}}})
    tower.write_config(port=wire.free_port())
    tower.env.pop("AIRBAND_INTERNAL", None)
    tower.start()
    deliver = ["--deliver-command", json.dumps([sys.executable, AGENT, "deliver", BIN, "shopper", shop, got])]
    tower.run("report", "--id", "shopper", "--harness", "stand-in", "--cwd", shop, *deliver, "said", "Ready.")
    sign = until(lambda: next((a.get("callsign") for a in tower.roster() if a.get("id") == "shopper"), None))
    callsign = f"{sign['project']} {sign['number']}"

    with s.section("an agent written into memory runs only once the user allows it"):
        tools, _ = mcp(tower, "shopper")
        s.check("a session he opened himself is given sending him files and none of the engine's tools", "send_to_user" in tools and not {"engine", "set_worker", "ask_user"} & set(tools), tools)
        write(tower, "agents/inbox.md", f'+++\nname = "inbox"\nsession = "{callsign}"\nharness = "stand-in"\n[[when]]\nat = "{soon(25)}"\ngate = "echo 2 new; exit 0"\nprompt = "Draft replies."\n+++\nYou answer the shop\'s inbox.\n')
        s.must("it waits on the user", until(lambda: agent(tower, "inbox").get("state") == "asking"), engine(tower))
        c = until(lambda: card(tower, '"inbox"'))
        s.must("the card shows its file whole", c and "You answer the shop's inbox." in whole(tower, c) and "echo 2 new" in whole(tower, c), c and whole(tower, c))
        s.check("nothing runs before", "refused" in tower.run("engine", "run", "inbox").stderr + tower.run("engine", "run", "inbox").stdout or not given(got))
        allow(s, tower, "inbox", "the new agent")

    with s.section("a trigger runs by itself at its time: charter, words, what its gate printed; and ends as an event"):
        heard = until(lambda: given(got), 60)
        s.check("the agent is given its charter, the trigger's words and what its gate printed", heard and "You answer the shop's inbox." in heard[0]["heard"] and "Draft replies." in heard[0]["heard"] and "2 new" in heard[0]["heard"], heard)
        done = until(lambda: next((r for r in runs_of(tower, "inbox") if r["state"] == "done"), None))
        s.check("the run is done when its turn ends, with what the agent said", done and (done.get("said") or "").startswith("Done:"), runs_of(tower, "inbox"))
        s.check("and it is an event, run.done", until(lambda: any(e["topic"] == "run.done" and e["from"].endswith("/inbox") for e in engine(tower).get("events", []))))
        tools, _ = mcp(tower, "shopper")
        s.check("the session an agent defined in memory runs in is given the engine's tools", {"engine", "run_agent", "set_worker", "publish_event", "recall", "ask_user", "get_answer"} <= set(tools), tools)

    with s.section("a gate that finds nothing wakes nobody"):
        write(tower, "agents/quiet.md", f'+++\nname = "quiet"\nsession = "{callsign}"\n[[when]]\nat = "{soon(5)}"\ngate = "exit 1"\n+++\nNever told.\n')
        allow(s, tower, "quiet", "the quiet one")
        before = len(given(got))
        quiet = until(lambda: next((r for r in runs_of(tower, "quiet") if r["state"] == "quiet"), None), 40)
        s.check("its run is quiet, and the agent was told nothing", quiet and len(given(got)) == before, runs_of(tower, "quiet"))

    with s.section("an event wakes the agent waiting on its topic, in a session of its own"):
        write(tower, "agents/lead.md", '+++\nname = "lead"\nharness = "stand-in"\n[[when]]\non = "shops.*"\n+++\nYou lead the shop agents.\n')
        allow(s, tower, "lead", "the lead")
        r = tower.run("engine", "event", "shops.new-list", "120 new stores in lists/today.csv")
        s.must("an event is published", r.returncode == 0 and "published shops.new-list" in r.stdout, r.stdout + r.stderr)
        heard = until(lambda: given(carried), 40)
        s.check("the lead is started, held, and told its charter and the event", heard and "You lead the shop agents." in heard[0]["heard"] and "shops.new-list" in heard[0]["heard"] and "120 new stores" in heard[0]["heard"], heard)
        s.check("and it keeps that session", until(lambda: agent(tower, "lead").get("agent")), agent(tower, "lead"))

    with s.section("a changed file waits on the user again, and the version he allowed runs meanwhile"):
        write(tower, "agents/quiet.md", f'+++\nname = "quiet"\nsession = "{callsign}"\npaused = true\n+++\nChanged.\n')
        s.check("asking again, on a card", until(lambda: agent(tower, "quiet").get("card") and "waits on the user's Allow" in (agent(tower, "quiet").get("why") or "")), agent(tower, "quiet"))
        s.check("and it runs as it was", agent(tower, "quiet").get("state") == "here", agent(tower, "quiet"))

    with s.section("all of it outlives a restart of the tower"):
        tower.restart()
        after = {a["name"]: a["state"] for a in engine(tower).get("agents", [])}
        s.check("each agent as it was", after.get("inbox") == "here" and after.get("lead") == "here" and after.get("quiet") == "here", after)
        s.check("with its runs", any(r["state"] == "done" for r in runs_of(tower, "inbox")))

    with s.section("memory is searched"):
        write(tower, "shops/brief.md", "Research found 41,212 fake stores; three were suspended today.\n")
        found = until(lambda: (lambda f: f if f.get("found") else None)(json.loads(tower.run("engine", "recall", "suspended", "--json").stdout or "{}")))
        s.check("recall finds the file with the passage", found and found["found"][0]["path"] == "shops/brief.md" and "suspended" in found["found"][0]["text"], found)
        _, [(err, by_tool)] = mcp(tower, "shopper", ("recall", {"query": "fake stores"}))
        s.check("and so does the recall tool", not err and any(f["path"] == "shops/brief.md" for f in by_tool.get("found", [])), by_tool)

    with s.section("a question the user answers goes back to the agent that asked, and is kept"):
        before = len(given(got))
        _, [(err, q)] = mcp(tower, "shopper", ("ask_user", {"question": "Send this reply to the merchant?", "detail": "Hi, the copy of your store is down.", "options": ["Send", "Hold"]}))
        s.must("it is asked", not err and q.get("state") == "waiting", q)
        c = until(lambda: card(tower, "Send this reply"))
        s.must("a card with its answers as buttons and the text beneath", c and c.get("options") == ["Send", "Hold"] and "the copy of your store is down" in whole(tower, c), c and whole(tower, c))
        tower.utter("Send", re=c["id"])
        told = until(lambda: given(got)[before:])
        s.check("the answer goes to the agent under the question's id", told and q["id"] in told[0]["heard"] and "The user answered: Send" in told[0]["heard"], told)
        _, [(err, kept)] = mcp(tower, "shopper", ("get_answer", {"id": q["id"]}))
        s.check("and is kept: get_answer has it", kept.get("state") == "answered" and kept.get("answer") == "Send", kept)

    with s.section("an agent whose session has ended is carried on, held, and runs in it"):
        tower.run("report", "--id", "shopper", "--harness", "stand-in", "--cwd", shop, "signoff")
        s.must("its session has gone from the radio", until(lambda: not any(a.get("id") == "shopper" for a in tower.roster())))
        before = len(given(carried))
        r = tower.run("engine", "run", "inbox", "Tidy the drafts.")
        s.must("run now", r.returncode == 0, r.stdout + r.stderr)
        heard = until(lambda: given(carried)[before:], 40)
        s.check("its session was carried on, held, and given the words", heard and "Tidy the drafts." in heard[0]["heard"], heard)
