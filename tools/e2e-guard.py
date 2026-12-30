#!/usr/bin/env python3
"""End to end, for a tower that hangs: real towers, throwaway homes, and the real guard.

    tools/e2e-guard.py

A tower is made to hang by stopping its process where it is (SIGSTOP): it is still there, its port still takes
connections, and it answers nothing. The guard has to see it, end it, and, when it is the second time since an
update, put the version before it back. The suite starts the tower again, as the system does for his. Two towers
hang side by side, one for the first time and one for the second. Nothing of his is touched: a build with the
stand-ins never reaches the service his tower runs under, and the only processes ended are the ones the run started.
"""
import json, os, shutil, signal, subprocess, time

from harness import BIN, Suite, until

# three asks and a last one, with room for a busy computer
HANGS_WITHIN = 75


def guard_of(s, tower):
    proc = subprocess.Popen([BIN, "update", "guard"], env=tower.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    s.on_end(lambda: (proc.kill(), proc.wait()))
    return proc


def kept(tower):
    try:
        with open(os.path.join(tower.home, ".airband", "update.json")) as f:
            return json.load(f)
    except FileNotFoundError:
        return {}


def ended_by_the_guard(tower):
    return tower.proc.poll() == -signal.SIGKILL


with Suite("guard") as s:
    once, twice = s.tower("once"), s.tower("twice")
    once.start(), twice.start()
    version = twice.status()["version"]

    # the second was updated an hour ago, and has hung once since
    folder = os.path.join(twice.home, ".airband")
    os.makedirs(os.path.join(folder, "bin"), exist_ok=True)
    now, before = int(time.time()), "#!/bin/sh\necho '{\"version\": \"0.0.1\"}'\n"
    shutil.copy(BIN, os.path.join(folder, "bin", "airband"))
    with open(os.path.join(folder, "bin", "airband.previous"), "w") as f:
        f.write(before)
    os.chmod(os.path.join(folder, "bin", "airband.previous"), 0o755)
    with open(os.path.join(folder, "update.json"), "w") as f:
        json.dump({"last": {"from": "0.0.1", "to": version, "at": now - 3600, "turned": "up"}, "hung": [{"version": version, "at": now - 1800, "told": True}]}, f)

    guards = [guard_of(s, once), guard_of(s, twice)]
    with s.section("One guard for a home"):
        time.sleep(8)
        second = guard_of(s, once)
        s.check("a second guard ends at once", until(lambda: second.poll() == 0, 10), second.poll())
        s.check("a tower that answers is left alone", once.proc.poll() is None and twice.proc.poll() is None and guards[0].poll() is None)

    with s.section("The tower hangs"):
        began = time.time()
        for t in (once, twice):
            os.kill(t.proc.pid, signal.SIGSTOP)
        s.must("the guard ends the one that hangs", until(lambda: ended_by_the_guard(once), HANGS_WITHIN), once.proc.poll())
        print(f"        after {time.time() - began:.0f} seconds", flush=True)
        s.check("a first hang puts nothing back", not kept(once).get("bad") and len(kept(once).get("hung", [])) == 1, kept(once))
        once.start()
        s.check("it answers again", once.status() is not None)
        s.check("he is told", until(lambda: "restarted itself" in json.dumps(once.feed()), 10), once.feed())
        s.check("and the guard goes on", guards[0].poll() is None)

    with s.section("It hangs again after an update"):
        s.must("the guard ends it", until(lambda: ended_by_the_guard(twice), HANGS_WITHIN), twice.proc.poll())
        with open(os.path.join(folder, "bin", "airband"), "rb") as f:
            s.check("the version before is back in place", f.read() == before.encode())
        s.check("and the one that hung is never tried again", kept(twice).get("bad") == [version] and kept(twice)["last"]["turned"] == "back", kept(twice))
        twice.start()
        s.check("he is told which", until(lambda: "went back to 0.0.1" in json.dumps(twice.feed()), 10), twice.feed())
