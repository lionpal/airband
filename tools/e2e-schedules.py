#!/usr/bin/env python3
"""End to end, for schedules and questions put to him on purpose (docs/design/schedules.md): a real tower, a
throwaway home, stand-in agents (tools/stand_ins/agent.py), and the tools an agent calls (`airband mcp`).

    tools/e2e-schedules.py

An agent asks for a schedule with its `schedule` tool; his card shows it and his Allow turns it on; a run gives
the agent its words with what its gate printed, and ends with the agent's turn; a gate that finds nothing wakes
nobody; a schedule outlives a restart of the tower; one whose agent's session has ended carries that session on,
held, and runs in it; and a question an agent puts to him comes back to it with his answer, kept.
"""
import json, os, subprocess, sys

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
    """All of a line, as his phone fetches it when he opens it."""
    return (tower.http("GET", wire.path("Message", id=line["id"]))[1] or {}).get("text", "")


def listed(tower):
    r = tower.run("schedules", "--json")
    return json.loads(r.stdout) if r.returncode == 0 else {}


def runs_of(tower, name):
    return next((l.get("runs", []) for l in listed(tower).get("schedules", []) if l["name"] == name), [])


with Suite("schedules") as s:
    shop, got, carried = s.folder("code", "shop"), os.path.join(s.work, "got"), os.path.join(s.work, "carried")
    for d in (shop,):
        subprocess.run(["git", "init", "-q", d], check=True)
    tower = s.tower(station="sched", schedules_on=True, launcher="stand-in", launchers={
        "stand-in": {"harness": "stand-in", "argv": [sys.executable, AGENT, "held", BIN, "{id}", "{cwd}", carried],
                     "held": {"by": "lines", "fresh": [], "resume": [], "line": '{"text":{text}}', "stop": '{"stop":"{id}"}'}}})
    tower.write_config(port=wire.free_port())
    tower.env.pop("AIRBAND_INTERNAL", None)
    tower.start()
    deliver = ["--deliver-command", json.dumps([sys.executable, AGENT, "deliver", BIN, "shopper", shop, got])]
    tower.run("report", "--id", "shopper", "--harness", "script", "--cwd", shop, *deliver, "said", "Ready.")

    with s.section("an agent asks for a schedule, and he allows it on his card"):
        tools, [(err, made)] = mcp(tower, "shopper", ("schedule", {"name": "Inbox check", "cron": "7,37 7-22 * * *", "prompt": "Look at the inbox and draft replies.", "gate": "echo 2 new; exit 0"}))
        s.check("the tools are listed while schedules are on", {"schedule", "list_schedules", "change_schedule", "ask_user", "get_answer"} <= set(tools), tools)
        s.must("it is kept, waiting on him", not err and made.get("made") == "asking" and made["schedule"]["state"] == "asking", made)
        c = until(lambda: card(tower, "Inbox check"))
        s.must("a card shows it: when, and the check it runs first", c and "7,37 7-22 * * *" in whole(tower, c) and "echo 2 new" in whole(tower, c), c and whole(tower, c))
        tower.utter("Allow", re=c["id"], act={"kind": "verdict", "allow": True})
        s.must("his Allow turns it on", until(lambda: any(l["name"] == "Inbox check" and l["state"] == "on" for l in listed(tower).get("schedules", []))))
        s.check("nothing ran when he allowed it", not given(got))

    with s.section("a run: its gate, its words to the agent, and its end with the agent's turn"):
        s.must("run now", tower.run("schedules", "run", "Inbox check").returncode == 0)
        heard = until(lambda: given(got))
        s.check("the agent was given the schedule's words and what its gate printed", heard and "Look at the inbox and draft replies." in heard[0]["heard"] and "2 new" in heard[0]["heard"], heard)
        done = until(lambda: next((r for r in runs_of(tower, "Inbox check") if r["state"] == "done"), None))
        s.check("the run is done when its turn ends, with what the agent said", done and (done.get("said") or "").startswith("Done:"), runs_of(tower, "Inbox check"))

    with s.section("a gate that finds nothing wakes nobody"):
        _, [(err, made)] = mcp(tower, "shopper", ("schedule", {"name": "Quiet", "every_minutes": 30, "prompt": "Never told.", "gate": "exit 1"}))
        c = until(lambda: card(tower, "Quiet"))
        tower.utter("Allow", re=c["id"], act={"kind": "verdict", "allow": True})
        until(lambda: any(l["name"] == "Quiet" and l["state"] == "on" for l in listed(tower).get("schedules", [])))
        before = len(given(got))
        tower.run("schedules", "run", "Quiet")
        quiet = until(lambda: next((r for r in runs_of(tower, "Quiet") if r["state"] == "quiet"), None))
        s.check("the run is quiet, and the agent was told nothing", quiet and len(given(got)) == before, runs_of(tower, "Quiet"))

    with s.section("a schedule runs by itself when its time comes"):
        import datetime
        soon = (datetime.datetime.now().astimezone() + datetime.timedelta(seconds=20)).replace(microsecond=0).isoformat()
        _, [(err, made)] = mcp(tower, "shopper", ("schedule", {"name": "Once soon", "at": soon, "prompt": "The time has come."}))
        c = until(lambda: card(tower, "Once soon"))
        s.must("asked for", c is not None, made)
        tower.utter("Allow", re=c["id"], act={"kind": "verdict", "allow": True})
        before = len(given(got))
        heard = until(lambda: given(got)[before:], 60)
        s.check("its agent is given its words at its time, with nobody asking", heard and "The time has come." in heard[0]["heard"], heard)
        s.check("and a one-off is over once it has run", until(lambda: any(l["name"] == "Once soon" and l["state"] == "over" for l in listed(tower).get("schedules", []))))

    with s.section("schedules outlive a restart of the tower"):
        tower.restart()
        after = {l["name"]: l["state"] for l in listed(tower).get("schedules", [])}
        s.check("all are kept, as they were", after == {"Inbox check": "on", "Quiet": "on", "Once soon": "over"}, after)
        s.check("with their runs", any(r["state"] == "done" for r in runs_of(tower, "Inbox check")))

    with s.section("a question he answers goes back to the agent that asked, and is kept"):
        before = len(given(got))
        _, [(err, q)] = mcp(tower, "shopper", ("ask_user", {"question": "Send this reply to the merchant?", "detail": "Hi, the copy of your store is down.", "options": ["Send", "Hold"]}))
        s.must("it is asked", not err and q.get("state") == "waiting", q)
        c = until(lambda: card(tower, "Send this reply"))
        s.must("a card with its answers as buttons and the text beneath", c and c.get("options") == ["Send", "Hold"] and "the copy of your store is down" in whole(tower, c), c and whole(tower, c))
        tower.utter("Send", re=c["id"])
        told = until(lambda: given(got)[before:])
        s.check("his answer goes to the agent under the question's id", told and q["id"] in told[0]["heard"] and "The user answered: Send" in told[0]["heard"], told)
        _, [(err, kept)] = mcp(tower, "shopper", ("get_answer", {"id": q["id"]}))
        s.check("and is kept: get_answer has it", kept.get("state") == "answered" and kept.get("answer") == "Send", kept)

    with s.section("a schedule whose agent's session has ended carries it on, held, and runs in it"):
        tower.run("report", "--id", "gone-1", "--harness", "stand-in", "--cwd", shop, *deliver, "said", "Ready.")
        _, [(err, made)] = mcp(tower, "gone-1", ("schedule", {"name": "Nightly", "cron": "0 3 * * *", "prompt": "Tidy the branches."}))
        c = until(lambda: card(tower, "Nightly"))
        s.must("asked for", c is not None, made)
        tower.utter("Allow", re=c["id"], act={"kind": "verdict", "allow": True})
        until(lambda: any(l["name"] == "Nightly" and l["state"] == "on" for l in listed(tower).get("schedules", [])))
        tower.run("report", "--id", "gone-1", "--harness", "stand-in", "--cwd", shop, "signoff")
        s.must("its agent has gone from the radio", until(lambda: not any(a.get("id") == "gone-1" for a in tower.roster())))
        tower.run("schedules", "run", "Nightly")
        heard = until(lambda: given(carried), 40)
        s.check("its session was carried on, held, and given the run's words", heard and "Tidy the branches." in heard[0]["heard"], heard)
        done = until(lambda: next((r for r in runs_of(tower, "Nightly") if r["state"] == "done"), None), 30)
        s.check("and the run ended with its turn", done is not None, runs_of(tower, "Nightly"))
