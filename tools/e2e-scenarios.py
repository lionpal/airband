#!/usr/bin/env python3
"""End to end, for the paths the audits keep finding faults in: the tower kept across a restart, files of its
own that are damaged, a report handed over twice, and his reply to something said a while back.

    cargo build --release && tools/e2e-scenarios.py      about a minute, no model calls

A real tower in a throwaway home and stand-in agents that report with `airband report`, as in tools/e2e-held.py.
Each check names the audit-5 finding it covers (N24, A-5, ...), so a failure says which one is back. What the
phone keeps across a reconnect or a relaunch, and two computers at once, are tried in the phone core's own tests
(crates/airband-radio/src/desk/tests/scenarios.rs), where the desk can be driven without a screen.
"""
import os, signal, sqlite3, subprocess
import wire
from harness import Suite, until

with Suite("scenarios") as s:
    got = s.folder("got")
    shop, docs = s.folder("code", "shop"), s.folder("code", "docs")
    tower = s.tower(station="scenarios").start()
    # a tower stopped part way through is let go on again before it is ended
    s.on_end(lambda: tower.proc and tower.proc.poll() is None and tower.proc.send_signal(signal.SIGCONT))

    def report(agent, cwd, *words, timeout=30):
        """An agent saying something, as its tool's hook says it. What it is sent arrives in got/<agent>."""
        return tower.report(agent, cwd, *words, deliver=os.path.join(got, agent), timeout=timeout)

    def received(agent):
        path = os.path.join(got, agent)
        if not os.path.exists(path):
            return ""
        with open(path) as f:
            return f.read()

    def forget(agent):
        open(os.path.join(got, agent), "w").close()

    def said_by(agent, text):
        """The agent's message that is exactly `text`, or None."""
        return next((m for m in tower.messages() if m.get("text") == text and m.get("agent") == agent), None)

    def roster_ids():
        return {a["id"] for a in tower.roster()}

    def refused_start():
        """`airband run` on files it cannot read: it must end, with a reason. What it did, as (code, said)."""
        try:
            r = tower.run("run", timeout=20)
            return r.returncode, (r.stderr or r.stdout).strip()
        except subprocess.TimeoutExpired:
            return 0, ""  # it ran on, on files it could not read

    report("a1", shop, "checkin")
    report("b1", docs, "checkin")
    s.must("both agents are on the radio", until(lambda: {"a1", "b1"} <= roster_ids()), roster_ids())

    with s.section("His reply to something said a while back (the quote line)"):
        question = "Should the cart keep items for a week or a month?"
        report("a1", shop, "said", question)
        asked = s.must("its question is in the chat", until(lambda: said_by("a1", question)))
        report("a1", shop, "said", "Meanwhile I tidied the checkout tests.")
        s.must("and what it said since", until(lambda: said_by("a1", "Meanwhile I tidied the checkout tests.")))
        forget("a1")
        s.must("his answer is taken", tower.utter("A month.", re=asked["id"]) is not None)
        handed = until(lambda: received("a1"))
        s.check("an agent that spoke since its question gets the question quoted with his answer", question in handed and "A month." in handed, handed[-300:])
        # its newest message, with nothing said either way since
        newest = "The cart now keeps items for a month."
        report("a1", shop, "said", newest)
        latest = s.must("its newest message is in the chat", until(lambda: said_by("a1", newest)))
        forget("a1")
        s.must("his reply is taken", tower.utter("Thanks.", re=latest["id"]) is not None)
        handed = until(lambda: received("a1"))
        s.check("a reply to its newest message carries no quote", "Thanks." in handed and newest not in handed, handed[-300:])

    with s.section("Kept across a restart of the tower"):
        # a question its tool marked as one, so no model is needed to know it is
        report("b1", docs, "asked", "Is the guide to go out today?")
        question = s.must("its question is in the chat", until(lambda: said_by("b1", "Is the guide to go out today?")))
        team = next((a.get("team") for a in tower.roster() if a["id"] == "b1"), None)
        renamed = tower.http("POST", wire.path("RenameTeam"), {"team": team, "to": "handbook"})
        # an agent he names from his phone: told what it is called now, and every radio says so
        a1_was = next((a.get("callsign") for a in tower.roster() if a["id"] == "a1"), {})
        named = tower.http("POST", wire.path("RenameAgent"), {"agent": "a1", "to": "  Invoices "})
        a1 = next((a for a in tower.roster() if a["id"] == "a1"), {})
        s.check("an agent he renames is called that at once, after its team's name", named[0] == 200 and (named[1] or {}).get("callsign", {}).get("number") == "invoices" and a1.get("callsign", {}).get("number") == "invoices" and a1.get("callsign", {}).get("named") and a1.get("renames") is True, (named, a1))
        bad = tower.http("POST", wire.path("RenameAgent"), {"agent": "a1", "to": "!!"})[1]
        s.check("a name with no letters is refused with why, and nothing is renamed", wire.refusal(bad) == "told" and wire.reason(bad) and next((a.get("callsign", {}).get("number") for a in tower.roster() if a["id"] == "a1"), None) == "invoices", (bad, a1_was))
        before = [m["id"] for m in tower.messages()]
        tower.restart()
        after = [m["id"] for m in tower.messages()]
        s.check("the chat is all there after a restart", before and all(i in after for i in before), (len(before), len(after)))
        s.check("both agents are still on the radio", {"a1", "b1"} <= roster_ids(), roster_ids())
        b1 = next((a for a in tower.roster() if a["id"] == "b1"), {})
        s.check("a team he renamed keeps its name", renamed[0] == 200 and b1.get("callsign", {}).get("project") == "handbook", (renamed, b1.get("callsign"), b1.get("team")))
        a1 = next((a for a in tower.roster() if a["id"] == "a1"), {})
        s.check("an agent he renamed keeps its name", a1.get("callsign", {}).get("number") == "invoices", a1.get("callsign"))
        still = next((m for m in tower.messages() if m["id"] == question["id"]), {})
        s.check("a question that was open is still open", still.get("open") or still.get("needs_you"), still)
        # N12: an agent that has gone is let go, and that is kept: it does not come back with the next restart
        gone = subprocess.Popen(["sleep", "30"])
        s.on_end(lambda: gone.poll() is None and gone.kill())
        report("c1", shop, "--pid", str(gone.pid), "checkin")
        s.must("an agent with a process of its own checks in", until(lambda: "c1" in roster_ids()))
        gone.kill()
        gone.wait()
        let_go = until(lambda: "c1" not in roster_ids(), 40)
        tower.restart()
        s.check("N12: an agent whose process ended is let go, and stays gone after a restart", let_go and "c1" not in roster_ids(), roster_ids())

    with s.section("A report the tower took late is taken once (N43)"):
        late_words = "Said while the tower was slow."
        tower.proc.send_signal(signal.SIGSTOP)
        late = report("a1", shop, "said", late_words)
        tower.proc.send_signal(signal.SIGCONT)
        # the tower takes what was kept for it every five seconds: once it is in the chat, it has been taken
        until(lambda: said_by("a1", late_words), 20)
        times = sum(m.get("text") == late_words for m in tower.messages())
        s.check("N43: a report that timed out while the tower was slow, and that it then took, is in the chat once", times == 1, f"{times} times; the report ended with {late.returncode}")

    with s.section("Files of the tower's own that are damaged (A-5, N14)"):
        # the tower keeps its tables in its database; something an agent made (its links) puts one there to damage
        report("a1", shop, "made", "https://preview.example.com/build/1", "A preview")
        report("a1", shop, "said", "The preview is up.")
        db = os.path.join(tower.home, ".airband", "airband.db")

        def kept_tables():
            c = sqlite3.connect(db)
            try:
                return sorted(k for (k,) in c.execute("select key from state where key not like '%.unreadable'"))
            finally:
                c.close()

        def write(key, value):
            c = sqlite3.connect(db)
            try:
                c.execute("update state set value = ? where key = ?", (value, key))
                c.commit()
            finally:
                c.close()

        until(lambda: "links" in kept_tables(), 10)
        tower.stop()
        kept = kept_tables()
        s.must("the tower keeps some tables of its own to try this on", "links" in kept, kept)
        for key in kept:
            damaged = '{"damaged by the test ' + os.urandom(4).hex() + '"'
            write(key, damaged)
            tower.start()
            alive = tower.status() is not None
            # something for it to write
            report("a1", shop, "said", f"After {key} was damaged.")
            until(lambda: said_by("a1", f"After {key} was damaged."), 8)
            tower.stop()
            c = sqlite3.connect(db)
            try:
                aside = c.execute("select value from state where key = ?", (key + ".unreadable",)).fetchone()
            finally:
                c.close()
            s.check(f"A-5/N14: the kept {key} damaged: the tower still starts, and what was there is kept, never written over", alive and aside == (damaged,), f"started: {alive}, kept: {aside}")

        # a database that cannot be read at all: nothing is started on top of it, and it is left as it was
        good = {}
        for f in (db, db + "-wal", db + "-shm"):
            if os.path.exists(f):
                with open(f, "rb") as fh:
                    good[f] = fh.read()
                os.remove(f)
        junk = b"damaged by the test, not a database at all" * 100
        with open(db, "wb") as fh:
            fh.write(junk)
        code, said = refused_start()
        with open(db, "rb") as fh:
            left = fh.read()
        s.check("A-5/N14: a database that does not read stops the tower, with a reason, and is left as it was", code != 0 and said and left == junk, (code, len(said)))
        for f, data in good.items():
            with open(f, "wb") as fh:
                fh.write(data)

    with s.section("His settings damaged"):
        tower.stop()
        with open(tower.config_path, "rb") as fh:
            good = fh.read()
        cut = good[: len(good) // 2]
        with open(tower.config_path, "wb") as fh:
            fh.write(cut)
        code, said = refused_start()
        with open(tower.config_path, "rb") as fh:
            left = fh.read()
        s.check("a settings file that does not read stops the tower, with a reason, and is left as it was", code != 0 and said and left == cut, (code, len(said)))
        with open(tower.config_path, "wb") as fh:
            fh.write(good)
        s.check("and with them whole again, it starts", tower.start() is tower and tower.status() is not None)
