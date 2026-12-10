#!/usr/bin/env python3
"""End to end, for agents in his terminals when the computer restarts: a real tower, a throwaway home, and a
stand-in agent.

    tools/e2e-restart.py

An agent he started in a terminal reports to the tower with its process. The computer's restart is played as it
looks to the tower: the tower stops, the agent's process ends, and the tower's state was last written before the
computer started (its files are dated back to before the boot). The tower then starts, and carries the agent on,
held, with the same session and name: a message from his phone reaches it. A plain restart of the tower alone,
with an agent's terminal closed meanwhile, carries nothing on. Nothing of his is touched: the tower, its home and
its port are this run's own, and the only processes ended are the ones the run started.
"""
import json, os, signal, subprocess, sys, time

import wire
from harness import Suite, until

HERE = os.path.dirname(os.path.abspath(__file__))
ACP = os.path.join(HERE, "stand_ins", "acp.py")


def booted_at():
    """When this computer started, in seconds since 1970, as the system says."""
    if sys.platform == "darwin":
        said = subprocess.run(["sysctl", "-n", "kern.boottime"], capture_output=True, text=True).stdout
        return int(said.split("sec =")[1].split(",")[0])
    if sys.platform.startswith("linux"):
        with open("/proc/stat") as f:
            return next(int(l.split()[1]) for l in f if l.startswith("btime "))
    import ctypes
    return int(time.time() - ctypes.windll.kernel32.GetTickCount64() / 1000)


def named(f):
    for a in (f or {}).get("roster", []):
        if isinstance(a["callsign"], dict):
            a["callsign"] = f"{a['callsign']['project']} {a['callsign']['number']}"
    return f or {"roster": [], "messages": []}


with Suite("restart") as s:
    project, got = s.folder("code", "shop"), s.folder("got")
    subprocess.run(["git", "init", "-q", project], check=True)
    notes = os.path.join(got, "acp")
    tower = s.tower(station="restart", projects={"shop": project}, launcher="stand-acp", launchers={
        "stand-acp": {"harness": "stand-acp", "held": {"by": "acp", "program": [sys.executable, ACP, notes]}}})
    tower.write_config(port=wire.free_port(), resume_terminal_chats=True)
    db = os.path.join(tower.home, ".airband", "airband.db")
    s.on_end(lambda: [os.kill(int(p), signal.SIGTERM) for p in subprocess.run(["pgrep", "-f", notes], capture_output=True, text=True).stdout.split()])

    def feed():
        return named(tower.http("GET", wire.path("Feed") + "?since=0", radio="restart")[1])

    def one(ident):
        return next((a for a in feed()["roster"] if a["id"] == ident), None)

    def noted():
        return open(notes).read().split("\n") if os.path.exists(notes) else []

    def in_terminal(ident, pid):
        """An agent in a terminal of his, reporting with its process, as its tool's hooks report it."""
        agent = {"id": ident, "harness": "stand-acp", "cwd": project, "pid": pid, "deliver": {"kind": "command", "argv": ["true"]}}
        return tower.http("POST", wire.agent_path("Events"), {"schema": wire.AGENT_SCHEMA, "agent": agent, "event": {"type": "checkin"}}, token=tower.own)

    def computer_restarts(*ended):
        """The tower stops, the processes end, and the tower's state is dated to before the computer started."""
        tower.stop()
        for p in ended:
            p.kill(); p.wait()
        before = booted_at() - 60
        for f in (db, db + "-wal"):
            if os.path.exists(f):
                os.utime(f, (before, before))
        tower.start()

    tower.start()

    with s.section("The computer restarts"):
        terminal = subprocess.Popen(["sleep", "600"])
        s.on_end(terminal.kill)
        in_terminal("term-one", terminal.pid)
        s.must("an agent in his terminal is on the radio", until(lambda: one("term-one"), 10) and not one("term-one").get("held"), feed()["roster"])
        name = one("term-one")["callsign"]
        computer_restarts(terminal)
        s.check("once the tower is up, it is carried on, held, with the name it had",
                until(lambda: (one("term-one") or {}).get("held") and one("term-one")["callsign"] == name, 20), feed()["roster"])
        s.check("its own session is loaded again, not a new one", until(lambda: "load term-one" in noted(), 10), noted())
        ident = os.urandom(6).hex()
        said = until(lambda: (lambda t: t if (t or {}).get("state") == "answered" else None)(tower.http("POST", wire.path("Utterance"), {"text": "@" + name.replace(" ", "") + " say back after the restart", "id": ident}, radio="restart")[1]), 60)
        s.check("a message from his phone reaches it", until(lambda: "prompt say back after the restart" in noted(), 10), (said, noted()))

    with s.section("Only the tower restarts"):
        closed = subprocess.Popen(["sleep", "600"])
        s.on_end(closed.kill)
        in_terminal("term-two", closed.pid)
        s.must("another agent in his terminal is on the radio", until(lambda: one("term-two"), 10), feed()["roster"])
        tower.stop()
        closed.kill(); closed.wait()
        tower.start()
        time.sleep(3)
        s.check("its terminal closed while the tower was away: it is not carried on", one("term-two") is None and "load term-two" not in noted(), (feed()["roster"], noted()))
        s.check("and the one carried on before is still held", (one("term-one") or {}).get("held"), feed()["roster"])
