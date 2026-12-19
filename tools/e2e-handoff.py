#!/usr/bin/env python3
"""Handing an agent's work to a new session of another tool, through the radio route of a real tower: without a
note (the new session is given the recorded conversation), with one (it is given the note alone), refusals, and
an agent defined in memory whose file follows it."""
import json
import pathlib
import subprocess
import sys

from harness import Suite, until
import wire


with Suite("handoff") as suite:
    # the project is a clone of a repository both computers can reach, as his projects are
    def git(at, *args):
        done = subprocess.run(["git", "-c", "user.name=e2e", "-c", "user.email=e2e@example.invalid", "-c", "init.defaultBranch=main", *args], cwd=at, capture_output=True, text=True)
        suite.must("git " + args[0], done.returncode == 0, done.stderr)
        return done.stdout.strip()

    origin = pathlib.Path(suite.folder("origin.git"))
    git(origin, "init", "--bare", "-q")
    project = pathlib.Path(suite.folder("near")) / "workspace"
    git(project.parent, "clone", "-q", str(origin), "workspace")
    # the project is the same one on every computer by its remote's address: an address like a real one, which
    # git reads from the folder beside it
    ADDRESS = "https://git.example.com/acme/workspace.git"
    def addressed(clone):
        git(clone, "config", f"url.{origin}.insteadOf", ADDRESS)
        git(clone, "remote", "set-url", "origin", ADDRESS)
    addressed(project)
    (project / "document.txt").write_bytes(b"workspace contents")
    git(project, "add", "-A")
    git(project, "commit", "-q", "-m", "first")
    git(project, "push", "-q", "origin", "HEAD:main")
    # each stand-in tool writes what it is told to a file of its own
    program = "import sys; f=open(sys.argv[1], 'a', buffering=1); [f.write(s) for s in sys.stdin]"
    got = {name: pathlib.Path(suite.folder("got"), name + ".txt") for name in ("one", "two", "far")}

    def launcher(name, tool=None):
        return {
            "harness": f"tool-{tool or name}-fixture",
            "argv": [sys.executable, "-u", "-c", program, str(got[name])],
            "held": {"by": "lines", "fresh": [], "resume": [], "line": "{text}"},
        }

    relay = suite.relay().start()
    tower = suite.tower(station="near", relay=relay.base, launcher="one", launchers={"one": launcher("one"), "two": launcher("two")})
    for variable in ("AIRBAND_HELD", "AIRBAND_HELD_ID", "AIRBAND_INTERNAL"):
        tower.env.pop(variable, None)
    tower.write_config(port=wire.free_port())
    tower.start()

    def post(route, body):
        return tower.http("POST", wire.path(route), body)

    def told(name):
        return got[name].read_text() if got[name].exists() else ""

    def agent(ident):
        return next((a for a in tower.roster() if a["id"] == ident), None)

    def says(ident, tool, words):
        result = tower.run("report", "--id", ident, "--harness", f"tool-{tool}-fixture", "--cwd", str(project), "said", words)
        suite.must("the stand-in reports: " + words[:30], result.returncode == 0, result.stderr)

    def successor(known, tool):
        """The held agent of `tool` that is none of `known`."""
        return next((a for a in tower.roster() if a["id"] not in known and a.get("held") and not a.get("archived") and a.get("harness") == f"tool-{tool}-fixture"), None)

    status, made = post("Project", {"name": "workspace", "folder": str(project)})
    suite.must("the team opens with an agent of the first tool", status == 200, made)
    first = until(lambda: next((a["id"] for a in tower.roster() if a.get("held")), None))
    suite.must("its session is held", first, tower.roster())
    known = {first}
    suite.on_end(lambda: [post("End", {"agent": ident}) for ident in known])
    name = json.dumps(agent(first)["callsign"])
    tower.utter("count the words in document.txt", to=[first])
    until(lambda: "count the words" in told("one"))
    says(first, "one", "There are two words. I have not written that down anywhere yet.")

    with suite.section("what cannot begin is refused at once"):
        status, why = post("Handoff", {"agent": first, "tool": "no-such-tool"})
        suite.check("a tool nothing here starts is refused", status != 200 and "no-such-tool" in json.dumps(why), why)
        status, why = post("Handoff", {"agent": first, "computer": "nowhere"})
        suite.check("a computer that is not linked is refused", status != 200, why)
        status, why = post("Handoff", {"agent": "no-such-agent"})
        suite.check("an agent that is not here is refused", status != 200, why)
        suite.check("and the agent is as it was", agent(first) and not agent(first).get("archived"), agent(first))

    with suite.section("without a note, to another tool"):
        status, done = post("Handoff", {"agent": first, "tool": "tool-two-fixture"})
        suite.must("the handoff is taken", status == 200, done)
        second = until(lambda: successor(known, "two"), 60)
        suite.must("a session of the other tool carries it on", second, tower.roster())
        known.add(second["id"])
        second = second["id"]
        suite.check("under the old one's name", until(lambda: json.dumps(agent(second)["callsign"]) == name, 20), (name, agent(second)))
        suite.check("the old session is put away", until(lambda: (agent(first) or {}).get("archived"), 30), agent(first))
        heard = until(lambda: told("two") if "without writing a handoff note" in told("two") else None, 30)
        suite.check("it is told it takes over without a note", heard, told("two"))
        suite.check("and is given the conversation the tower recorded", heard and "There are two words" in heard and "count the words" in heard, heard)
        suite.check("the old tool was asked for nothing", "handed off" not in told("one"), told("one"))
        suite.check("the chat says what happened", until(lambda: any("Handed off from tool-one-fixture" in m.get("text", "") for m in tower.messages()), 20), tower.messages()[-4:])
        suite.check("the work is where it was", (project / "document.txt").read_bytes() == b"workspace contents")

    with suite.section("with a note, back to the first tool: a fresh context"):
        says(second, "two", "Understood, carrying on.")
        before = told("one")
        status, done = post("Handoff", {"agent": second, "tool": "tool-one-fixture", "note": True})
        suite.must("the handoff is taken", status == 200, done)
        suite.check("a second handoff of the same agent meanwhile is refused", post("Handoff", {"agent": second})[0] != 200)
        asked = until(lambda: "being handed off to a new session" in told("two"), 30)
        suite.must("the agent is asked for its note", asked, told("two"))
        suite.check("nothing new has started yet", successor(known, "one") is None, tower.roster())
        says(second, "two", "NOTE-7731: the count is two words; next, write it to count.txt on branch feat/count.")
        third = until(lambda: successor(known, "one"), 60)
        suite.must("a session of the first tool carries it on", third, tower.roster())
        known.add(third["id"])
        third = third["id"]
        new = until(lambda: told("one")[len(before):] if "NOTE-7731" in told("one")[len(before):] else None, 30)
        suite.check("it is given the note", new, told("one")[len(before):])
        suite.check("and what he said, word for word, before it", new and "count the words in document.txt" in new and new.index("count the words in document.txt") < new.index("NOTE-7731"), new)
        suite.check("and nothing else of the conversation: a fresh context", new and "Earlier conversation recorded" not in new and "There are two words" not in new, new)
        suite.check("the old session is put away", until(lambda: (agent(second) or {}).get("archived"), 30), agent(second))
        suite.check("under the same name still", until(lambda: json.dumps(agent(third)["callsign"]) == name, 20), agent(third))

    with suite.section("the same tool again: a new session of it"):
        says(third, "one", "Ready.")
        status, done = post("Handoff", {"agent": third})
        suite.must("a handoff that names no tool is taken", status == 200, done)
        fourth = until(lambda: successor(known, "one"), 60)
        suite.must("a new session of the same tool carries it on", fourth, tower.roster())
        known.add(fourth["id"])
        suite.check("and the one before it is put away", until(lambda: (agent(third) or {}).get("archived"), 30), agent(third))

    with suite.section("an agent defined in memory: its file follows it"):
        fourth = fourth["id"]
        says(fourth, "one", "Ready again.")
        agent_file = pathlib.Path(tower.home, ".airband", "memory", "agents", "inbox.md")
        agent_file.parent.mkdir(parents=True, exist_ok=True)
        agent_file.write_text(f'+++\nname = "inbox"\nsession = "{fourth}"\nfolder = "{project}"\nharness = "tool-one-fixture"\n\n[settings]\nmodel = "old-model"\n+++\n## Purpose\nAnswer the inbox.\n')

        def card():
            return next((m for m in tower.messages() if m.get("permission") and m.get("open") and '"inbox"' in m["text"]), None)

        asked = until(card, 40)
        suite.must("its file waits on the user's Allow", asked, tower.messages()[-3:])
        tower.utter("Allow", re=asked["id"], act={"kind": "verdict", "allow": True})
        suite.must("the session is that agent", until(lambda: (agent(fourth) or {}).get("defined_as") == "inbox", 40), agent(fourth))
        status, done = post("Handoff", {"agent": fourth, "tool": "tool-two-fixture"})
        suite.must("the handoff is taken", status == 200, done)
        fifth = until(lambda: successor(known, "two"), 60)
        suite.must("a session of the other tool carries it on", fifth, tower.roster())
        known.add(fifth["id"])
        fifth = fifth["id"]
        written = until(lambda: agent_file.read_text() if 'harness = "tool-two-fixture"' in agent_file.read_text() else None, 30)
        suite.check("its file says the new tool", written, agent_file.read_text())
        suite.check("and lets go of the old tool's settings", written and "old-model" not in written, written)
        suite.check("with the rest as he wrote it", written and 'name = "inbox"' in written and "## Purpose\nAnswer the inbox." in written, written)
        suite.check("the new session is that agent", until(lambda: (agent(fifth) or {}).get("defined_as") == "inbox", 40), agent(fifth))
        suite.check("and nothing waits on another Allow", not card(), card())

    with suite.section("to another of his computers, with the work in its folder"):
        far = suite.tower("far", station="far", relay=relay.base, launcher="far", launchers={"far": launcher("far", "two")})
        for variable in ("AIRBAND_HELD", "AIRBAND_HELD_ID", "AIRBAND_INTERNAL"):
            far.env.pop(variable, None)
        far.write_config(port=wire.free_port())
        far.start()
        secret = "5a" * 32
        for one, side, other in ((tower, "a", "far"), (far, "b", "near")):
            status, body = one.http("POST", wire.path("Peer"), {"change": "introduce", "secret": secret, "side": side, "name": other, "relay": relay.base})
            suite.must(f"{one.name} is introduced to {other}", status == 200, body)
        # each reaches the other through the relay before anything is handed over
        served = lambda t: next(iter((t.status() or {}).get("peers", [])), {}).get("link") == {"state": "relay"}
        suite.must("each serves the channel toward itself through the relay", until(lambda: served(tower) and served(far), 60), (tower.status() or {}).get("peers"))
        # its copy of the project there, with a team in it
        there = pathlib.Path(suite.folder("far-projects")) / "workspace"
        git(there.parent, "clone", "-q", str(origin), "workspace")
        addressed(there)
        status, made = far.http("POST", wire.path("Project"), {"name": "workspace", "folder": str(there)})
        suite.must("the project has a team there", status == 200, made)
        resident = until(lambda: next((a["id"] for a in far.roster() if a.get("held")), None))
        suite.must("with an agent of its own", resident, far.roster())
        suite.on_end(lambda: [far.http("POST", wire.path("End"), {"agent": a["id"]}) for a in far.roster()])
        # work that is not committed, and a file git has never seen
        (project / "document.txt").write_bytes(b"workspace contents, changed")
        (project / "count.txt").write_bytes(b"two")
        says(fifth, "two", "I changed document.txt and wrote count.txt; neither is committed.")
        status, done = post("Handoff", {"agent": fifth, "computer": "far", "tool": "tool-two-fixture"})
        suite.must("the handoff is taken", status == 200, done)
        arrived = until(lambda: next((a for a in far.roster() if a["id"] != resident and a.get("held") and not a.get("archived")), None), 90)
        suite.must("a session there carries it on", arrived, (far.roster(), tower.messages()[-3:]))
        heard = until(lambda: told("far") if "taking over this work" in told("far") else None, 30)
        suite.check("it is told where the work came from", heard and "on near" in heard, told("far"))
        suite.check("and is given the conversation", heard and "neither is committed" in heard, heard)
        folder = pathlib.Path(arrived.get("cwd") or there)
        places = [p for p in there.parent.iterdir() if (p / "count.txt").exists()]
        suite.check("the work that was not committed is there", places and (places[0] / "count.txt").read_bytes() == b"two" and (places[0] / "document.txt").read_bytes() == b"workspace contents, changed", [str(p) for p in there.parent.iterdir()])
        suite.check("the old session is put away here", until(lambda: (agent(fifth) or {}).get("archived"), 30), agent(fifth))
        suite.check("and the chat here says where it went", until(lambda: any("Handed off to tool-two-fixture on far" in m.get("text", "") for m in tower.messages()), 20), tower.messages()[-4:])
        suite.check("its file says it runs there now", until(lambda: 'home = "far"' in pathlib.Path(far.home, ".airband", "memory", "agents", "inbox.md").read_text() if pathlib.Path(far.home, ".airband", "memory", "agents", "inbox.md").exists() else False, 30))
