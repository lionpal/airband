"""A Gemini-format transcript and real hooks in a temporary home, through to the radio feed."""
import json
import uuid
from datetime import datetime, timezone
from pathlib import Path

from harness import Suite, Tower, until


with Suite("gemini-feed") as suite:
    project = suite.folder("project")
    tower = Tower(suite, projects={"scratch": project}, lan=False, updates_off=True)
    for key in list(tower.env):
        if key.startswith("AIRBAND_") and key != "AIRBAND_STAND_IN_NO_PRIVATE_NETWORK":
            tower.env.pop(key)
    tower.start()
    chat = str(uuid.uuid4())
    transcript = Path(tower.home) / ".gemini" / "antigravity-cli" / "brain" / chat / ".system_generated" / "logs" / "transcript_full.jsonl"
    transcript.parent.mkdir(parents=True)

    def hook(event, **fields):
        body = {"hookEventName": event, "conversationId": chat, "cwd": project, "transcriptPath": str(transcript), **fields}
        result = tower.run("hook", "antigravity-cli", input=json.dumps(body))
        suite.must(event + " hook accepted", result.returncode == 0, result.stderr)

    marker = str(uuid.uuid4())
    def step(index, text):
        return json.dumps({"step_index": index, "source": "USER_EXPLICIT", "type": "USER_INPUT", "status": "DONE",
                           "created_at": datetime.now(timezone.utc).isoformat().replace("+00:00", "Z"),
                           "content": "<USER_REQUEST>\n" + text + "\n</USER_REQUEST>"})

    def count():
        return sum(1 for m in tower.messages() if m.get("his") and marker in json.dumps(m))

    transcript.touch()
    hook("SessionStart")
    with transcript.open("a", encoding="utf8") as f:
        f.write(step(1, marker))
    hook("PreInvocation", invocationNum=0)
    suite.must("partial prompt stays out of the feed", count() == 0)
    with transcript.open("a", encoding="utf8") as f:
        f.write("\n" + step(2, "From the phone.\n\n" + marker) + "\n")
    hook("PreInvocation", invocationNum=0)
    suite.must("external prompt appears once and Airband echo stays out", until(lambda: count() == 1, 20))
    with transcript.open("a", encoding="utf8") as f:
        f.write(step(3, marker) + "\n")
    hook("PreInvocation", invocationNum=0)
    suite.must("second identical user message has its own feed entry", until(lambda: count() == 2, 20))
