#!/usr/bin/env python3
"""The built tower against the built relay, for the pull itself: which tower is pulling, what it got, and which kept
message it is still answering for (airband_core::relay::Pulling on the tower, the relay's pull and open). Each
half has tests against a stand-in for the other; this is the two real programs together, on this machine only.

    CARGO_TARGET_DIR=target/stand-ins cargo build --release -p airband-cli -p airband-relay --features airband-cli/stand-ins && CARGO_TARGET_DIR=target/stand-ins tools/e2e-pull.py
                                                         about a minute, no model calls

A relay on a throwaway folder, one tower, and then a second tower with the first one's settings copied (as when he
copies his settings to another computer): the second is told another computer serves the pairing, and the first
goes on serving it. Then the first is killed and started again, under a new id, while its old pull may still be
held open: it serves again with no word of another computer. Last, what he says while it is away is kept by the
relay and reaches the agent once, when it is back. Never a live relay. How each tower serves the pairing is read
from its own page (`/v1/status`), never from its log.
"""
import json, os, re, shutil, signal, subprocess
import wire
from harness import Suite, until

wire.require_stand_ins()
ANOTHER = {"state": "refused", "why": {"refused": "another_tower"}}

with Suite("pull-e2e") as s:
    relay = s.relay().start()
    project, got = s.folder("shop"), os.path.join(s.work, "got.txt")
    phone_home = s.folder("phone")
    os.makedirs(os.path.join(phone_home, ".airband"))
    phone_env = dict(os.environ, HOME=phone_home)
    stand_in = {"AIRBAND_STAND_IN_NO_PRIVATE_NETWORK": "1"}
    first = s.tower("first", env=stand_in, relay=relay.base, lan=False).start()

    def send(text, timeout=180):
        """He types something on the radio: what came of it ({"sent": ...} as the radio says it), or None."""
        r = subprocess.run([wire.BIN, "send", text, "--keep-trying", "--json", "--link", link], env=phone_env, capture_output=True, text=True, timeout=timeout)
        lines = r.stdout.strip().splitlines()
        return json.loads(lines[-1]).get("sent") if lines else None

    def received():
        if not os.path.exists(got):
            return ""
        with open(got) as f:
            return f.read()

    def link_of(tower):
        return (tower.paired(channel) or {}).get("link")

    paired = first.run("pair", "test")
    words = [w for w in paired.stdout.split() if w.startswith("airband:")]
    s.must("pairing makes a link", paired.returncode == 0 and words, paired.returncode)
    link = words[-1]
    channel = wire.keys_of(link)["channel"]
    s.must("the first tower serves the new pairing through the relay", until(lambda: first.link(channel) == "relay", 40), first.paired(channel))
    first.report("a1", project, "checkin", deliver=got)
    s.check("what he says reaches the agent through it", send("one") == "delivered" and "one" in received(), received())

    with s.section("The same settings on a second computer"):
        second = s.tower("second", env=stand_in)
        shutil.copytree(os.path.join(first.home, ".airband"), os.path.join(second.home, ".airband"), dirs_exist_ok=True, ignore=shutil.ignore_patterns("*.db*", "*.log", "*.sock", "*.lock"))
        # its own port, and its own tokens for this suite to read its page with; the pairing is the copied one
        second.write_config(port=wire.free_port(), token=second.own, radio_token=second.radio_token)
        second.start()
        s.check("the second is told another computer is serving this pairing", until(lambda: link_of(second) == ANOTHER, 40), link_of(second))
        s.check("and the first is never told so: it is the one serving", first.link(channel) == "relay", link_of(first))
        before = received().count("two")
        s.check("what he says still reaches the agent, once, through the first", send("two") == "delivered" and received().count("two") == before + 1, received())
        second.stop()

    with s.section("The first tower is killed and starts again, under a new id"):
        first.proc.send_signal(signal.SIGKILL)
        first.proc.wait(10)
        first.start()
        refusals = []
        # watched from the start: a refusal its old pull's place caused would show for a moment before it serves
        s.check("it serves the pairing again", until(lambda: (refusals.append(link_of(first)), first.link(channel) == "relay")[1], 40), link_of(first))
        s.check("what he says reaches the agent", send("three") == "delivered" and "three" in received(), received())
        s.check("with no word of another computer, though its old pull may still have been held open", ANOTHER not in refusals + [link_of(first)], refusals[-3:])

    with s.section("Away, then back"):
        first.stop()
        away = subprocess.Popen([wire.BIN, "send", "said while away", "--keep-trying", "--json", "--link", link], env=phone_env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        s.on_end(lambda: away.poll() is None and away.kill())
        held = os.path.join(relay.data, "held")
        # the relay keeps it (the phone first waits out the relay's call, then leaves it there) before the tower is back
        s.check("the relay keeps what he says while the computer is away", until(lambda: os.path.exists(held) and any(files for _, _, files in os.walk(held)), 150), os.listdir(relay.data))
        first.start()
        out, _ = away.communicate(timeout=150)
        s.check("the radio left it with the relay", (json.loads(out.strip().splitlines()[-1]) if out.strip() else {}).get("sent") == "left", out)
        s.check("once it is back, the kept words reach the agent once", until(lambda: received().count("said while away") >= 1, 60) and received().count("said while away") == 1, received())
        s.check("and the relay lets go of what it kept", until(lambda: not any(f.isdigit() for _, _, fs in os.walk(held) for f in fs), 30))
        # the relay writes no more than its own facts: never the channel's whole name
        with open(relay.logfile) as f:
            names = re.findall(r"\b[0-9a-f]{32}\b", f.read())
        s.check("the relay's log names no channel in full", not names, names[:3])
