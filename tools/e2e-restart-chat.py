"""Restart an ACP holder during a turn, through the same radio requests the phone sends."""
import os
from pathlib import Path
import sys

import wire
from harness import Suite, until

wire.require_stand_ins()
with Suite("restart-chat") as suite:
    project = suite.folder("shop")
    notes = Path(suite.work) / "prompts"
    program = str(Path(__file__).resolve().parent / "stand_ins" / "acp.py")
    tower = suite.tower(projects={"shop": project}, launcher="fixture",
                        launchers={"fixture": {"harness": "fixture", "held": {"by": "acp", "program": [sys.executable, program, str(notes)]}}})
    tower.env.pop("AIRBAND_INTERNAL", None)
    tower.start()
    reply = tower.utter("New chat in shop", act={"kind": "launch", "team": os.path.realpath(project), "tool": "fixture"})
    suite.must("the tower launches the disposable chat", reply and reply.get("effect", {}).get("effect") == "launching", reply)
    row = until(lambda: next((a for a in tower.roster() if a["harness"] == "fixture"), None))
    suite.must("the holder checks in", row)
    agent = row["id"]
    address = "@" + row["callsign"]["project"] + row["callsign"]["number"] + " "
    def prompts():
        return notes.read_text().splitlines() if notes.exists() else []
    def answers(text):
        return [m for m in tower.messages() if m.get("agent") == agent and m.get("text") == text]

    try:
        tower.utter(address + "work 90")
        suite.must("the old holder is mid-turn", until(lambda: "prompt work 90" in prompts()))
        tower.utter(address + "say queued reply")
        suite.must("the next turn is waiting", "prompt say queued reply" not in prompts())
        status, body = tower.http("POST", wire.path("Restart"), {"agent": agent})
        suite.must("the tower accepts Restart", status == 200, (status, body))
        suite.must("the same native session answers the queued message", until(lambda: "load ses-stand-in" in prompts() and answers("queued reply"), 15), prompts())
        status, _ = tower.http("POST", wire.agent_path("Events"), {
            "schema": wire.AGENT_SCHEMA, "agent": {"id": agent, "harness": "fixture"}, "event": {"type": "signoff"}
        }, token=tower.own)
        suite.must("the late sign-off is accepted", status == 200)
        tower.utter(address + "say after restart")
        suite.must("a new message gets a reply on the same chat", until(lambda: answers("after restart"), 15), prompts())
        suite.check("each turn went once", prompts().count("prompt say queued reply") == 1 and prompts().count("prompt say after restart") == 1)
    finally:
        tower.http("POST", wire.path("End"), {"agent": agent})
        suite.check("the disposable chat ends", until(lambda: all(a["id"] != agent for a in tower.roster()), 15))
