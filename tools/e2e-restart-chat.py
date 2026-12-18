"""Restart an ACP holder during a turn, through the same radio requests the phone sends."""
import base64
import json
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
                        launchers={"fixture": {"harness": "codex", "held": {"by": "acp", "program": [sys.executable, program, str(notes)]}}})
    tower.env.pop("AIRBAND_INTERNAL", None)
    home = Path(suite.folder("codex-home"))
    tower.env["CODEX_HOME"] = str(home)

    def login(workspace, generation):
        claims = {"https://api.openai.com/auth": {"chatgpt_user_id": "person", "chatgpt_account_id": workspace}}
        body = base64.urlsafe_b64encode(json.dumps(claims).encode()).decode().rstrip("=")
        tokens = {"id_token": f"head.{body}.signature", "access_token": f"fake-{generation}"}
        (home / "auth.json").write_text(json.dumps({"tokens": tokens}))

    login("first", 1)
    tower.start()
    reply = tower.utter("New chat in shop", act={"kind": "launch", "team": os.path.realpath(project), "tool": "codex"})
    suite.must("the tower launches the disposable chat", reply and reply.get("effect", {}).get("effect") == "launching", reply)
    row = until(lambda: next((a for a in tower.roster() if a["harness"] == "codex"), None))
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
            "schema": wire.AGENT_SCHEMA, "agent": {"id": agent, "harness": "codex"}, "event": {"type": "signoff"}
        }, token=tower.own)
        suite.must("the late sign-off is accepted", status == 200)
        tower.utter(address + "say after restart")
        suite.must("a new message gets a reply on the same chat", until(lambda: answers("after restart"), 15), prompts())
        suite.check("each turn went once", prompts().count("prompt say queued reply") == 1 and prompts().count("prompt say after restart") == 1)
        login("first", 2)
        tower.utter(address + "work 3")
        suite.must("a token refresh keeps the holder", until(lambda: "prompt work 3" in prompts()) and prompts().count("load ses-stand-in") == 1, prompts())
        login("second", 3)
        tower.utter(address + "say new workspace")
        suite.must("the active turn finishes", until(lambda: answers("worked"), 15), prompts())
        suite.must("the queued prompt reaches the same chat after the switch", until(lambda: answers("new workspace"), 20), prompts())
        tower.utter(address + "say still here")
        suite.must("the next turn works too", until(lambda: answers("still here"), 15), prompts())
        turns = [p for p in prompts() if p.startswith(("load ", "prompt "))]
        suite.check("one reload before the queued turn, no replay", turns[-4:] == [
            "prompt work 3", "load ses-stand-in", "prompt say new workspace", "prompt say still here"], turns)
    finally:
        tower.http("POST", wire.path("End"), {"agent": agent})
        suite.check("the disposable chat ends", until(lambda: all(a["id"] != agent for a in tower.roster()), 15))
