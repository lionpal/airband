#!/usr/bin/env python3
"""End to end, a new client added from one he already has (docs/pairing-from-phone.md): a relay and two towers of
this build, a phone paired with both, and a PC that is paired with both from the phone without `airband pair`.

    CARGO_TARGET_DIR=target/stand-ins cargo build --release -p airband-cli -p airband-relay --features airband-cli/stand-ins && CARGO_TARGET_DIR=target/stand-ins tools/e2e-join.py
                                                         about a minute, no model calls, no network

The phone and the PC are the radio core itself (its desk, as the apps run it), driven by the core's own test
`desk::tests::joining_live`, which this runs with what it made here. The PC's code names airband's relay; a build
with the stand-ins sends that to the relay here. Checked here, from the towers' side: each made exactly one pairing
for the PC, kept beside the phone's, and took it away again when the phone disconnected it; and no pairing link is
in any log.
"""
import json, os, subprocess
import wire
from harness import Suite

wire.require_stand_ins()
TOWERS = ("studio", "linux")

with Suite("join") as s:
    relay = s.relay().start()
    towers = [s.tower(name, station=name, relay=relay.base).start() for name in TOWERS]
    links = []
    for t in towers:
        paired = t.run("pair", "phone")
        words = [w for w in paired.stdout.split() if w.startswith("airband:")]
        s.must(f"{t.name} pairs the phone", paired.returncode == 0 and words, paired.returncode)
        links.append(words[-1])
    # the links are secrets: handed over in a file in the suite's own folder, never on a command line or printed
    given = os.path.join(s.work, "given.json")
    with open(given, "w") as f:
        json.dump({"links": links, "towers": list(TOWERS)}, f)

    host = relay.base.split("://", 1)[1]
    env = dict(os.environ, AIRBAND_E2E_JOIN=given, AIRBAND_STAND_IN_HOSTS=f"relay.airband.dev={host}")
    test = subprocess.run(["cargo", "test", "--release", "-p", "airband-radio", "--features", "stand-ins", "--lib", "desk::tests::joining_live", "--", "--ignored", "--nocapture"],
                          env=env, capture_output=True, text=True, timeout=900)
    said = test.stdout + test.stderr
    # what went wrong is the test's panic, wherever it is among cargo's lines
    wrong = said[said.find("panicked"):][:1500] if "panicked" in said else said[-1500:]
    s.must("the phone adds the PC to both towers through the relay, and disconnects it", test.returncode == 0 and "1 passed" in test.stdout, wrong)

    for t in towers:
        cfg = t.config()
        names = [p.get("name") for p in cfg.get("pairings", [])]
        s.check(f"{t.name} keeps only the phone's pairing once the PC is disconnected", names == ["phone"], names)
        # the phone told it what it is (its kind, its device); the PC's note went with its pairing
        notes = cfg.get("clients") or {}
        s.check(f"{t.name} keeps no note of the disconnected PC, and the phone's own", list(notes) == ["phone"] and notes["phone"].get("kind") == "phone", notes)
        with open(t.logfile, encoding="utf-8", errors="replace") as f:
            log = f.read()
        s.check(f"{t.name} said in its log that it added the client and took it away", "added at the request of" in log and "removed at the request of" in log, "")
        s.check(f"{t.name}'s log has no pairing link or secret in it", "airband://pair?" not in log and "secret=" not in log, "")
    with open(relay.logfile, encoding="utf-8", errors="replace") as f:
        said = f.read()
    s.check("the relay's log has no pairing link or secret in it", "airband://pair?" not in said and "secret=" not in said, "")
