#!/usr/bin/env python3
"""Does the tower's memory stay flat? A throwaway tower with no model is put through its everyday paths many
times over (agents reporting, saying what they are doing, a radio reading the feed and answering, his typed
messages read from a transcript), and its footprint is read as it goes.

    tools/soak.py            6,000 rounds
    tools/soak.py 20000      more

It keeps the last 1,000 messages in memory, so the footprint climbs until that many have been said and should
then stay where it is. The run fails if it is still climbing in the second half, and at once if the tower refuses
any request: a refused radio request would leave that half of the tower untried and the footprint flat for the
wrong reason. The footprint is what macOS's `footprint` says; on another system the run says it cannot read one
and fails, rather than calling zeros flat.
"""
import json, os, re, shutil, subprocess, sys, time

import wire
from harness import Suite

ROUNDS = int(sys.argv[1]) if len(sys.argv) > 1 and sys.argv[1].isdigit() else 6000
# a reading every twelfth of the run (every 500 rounds of 6,000), so a short run has a second half to compare too
STEP = max(50, ROUNDS // 12)
if not shutil.which("footprint"):
    sys.exit("soak: this system has no `footprint` (macOS's), so the tower's memory cannot be read here. Nothing was run.")


def footprint(pid):
    """The tower's footprint in MB, as `footprint` says it; None when it says nothing that can be read."""
    out = subprocess.run(["footprint", str(pid)], capture_output=True, text=True).stdout
    m = re.search(r"phys_footprint: (\d+(?:\.\d+)?) (KB|MB)", out)
    return float(m.group(1)) / (1024 if m.group(2) == "KB" else 1) if m else None


with Suite("soak") as s:
    projects = {p: s.folder("code", p) for p in ("catalog", "orders")}
    tower = s.tower(station="soak").start()
    transcripts = {a: os.path.join(s.work, f"{a}.jsonl") for a in ("a1", "a2", "a3")}
    refused = []

    def asked(what, answer):
        """Every request must be taken: one that is not is kept, and the run stops at the end of its round."""
        code, body = answer
        if code != 200:
            refused.append((what, code, wire.refusal(body)))
        return body

    def event(agent, project, kind, **more):
        return asked(f"event {kind}", tower.http("POST", wire.agent_path("Events"), {"schema": wire.AGENT_SCHEMA, "agent": {"id": agent, "harness": "claude-code", "cwd": projects[project], "meta": {"transcript": transcripts[agent]},
                     "deliver": {"kind": "command", "argv": ["true"]}}, "event": {"type": kind, **more}}, token=tower.own))

    filler = "The supplier import ran and every row was checked against the catalog. " * 8
    readings, since, started = [], 0, time.monotonic()
    for n in range(1, ROUNDS + 1):
        agent, project = (("a1", "catalog"), ("a2", "catalog"), ("a3", "orders"))[n % 3]
        stamp = time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime())
        with open(transcripts[agent], "a") as f:
            f.write(json.dumps({"type": "user", "uuid": f"{n:032x}", "timestamp": stamp, "origin": {"kind": "human"}, "message": {"role": "user", "content": f"round {n}: check the import again"}}) + "\n")
            f.write(json.dumps({"type": "assistant", "effort": "high", "message": {"model": "claude-opus-4-7", "content": [{"type": "tool_use", "name": "Bash", "input": {"command": "npm test", "description": f"Run the tests, round {n}"}}]}}) + "\n")
        event(agent, project, "working")
        event(agent, project, "activity", text=f"Running the tests, round {n}")
        event(agent, project, "said", text=f"Round {n}. {filler}")
        f = asked("feed", tower.http("GET", wire.path("Feed") + f"?since={since}&limit=50", radio="soak"))
        if f:
            since = f["rev"]
        if n % 5 == 0:
            asked("utterance", tower.http("POST", wire.path("Utterance"), {"text": f"@catalog keep going, round {n}", "id": os.urandom(6).hex()}, radio="soak"))
        if refused:
            s.must(f"every request of round {n} is taken", False, refused[:3])
        if n % STEP == 0 or n == 100:
            mb = footprint(tower.proc.pid)
            s.must("the tower's footprint can be read", mb is not None)
            readings.append((n, mb))
            print(f"  after {n:>6} rounds: {mb:.1f} MB", flush=True)
    s.check(f"every request of all {ROUNDS} rounds is taken", not refused)
    half = [mb for n, mb in readings if n >= ROUNDS // 2]
    s.must("there are footprints from the second half to compare", len(half) >= 2, readings)
    grew = half[-1] - half[0]
    print(f"{ROUNDS} rounds in {time.monotonic() - started:.0f} s. Second half: {half[0]:.1f} MB to {half[-1]:.1f} MB.")
    s.check(f"the footprint is flat over the second half (it grew {grew:.1f} MB)", grew < 1.0)
