#!/usr/bin/env python3
"""End to end, with a real Antigravity CLI (`agy`) and real model calls: a real tower in a throwaway home.

    GEMINI_API_KEY=… tools/e2e-antigravity.py

It needs `agy` on the PATH and a Gemini API key in the environment (tools/suites.py runs it only where both are,
as `gemini_key`; run by hand without them, each part is skipped and says why). agy is told to use the key
(`"modelProvider": "gemini"` in its settings, in the throwaway home), and the tower's summaries are written with it
(Gemini Flash-Lite, as tools/e2e.py --gemini has it: in the throwaway tower's settings, private to this user, and
taken out of them when the run ends, kept folder or not). It is never printed or put on a command line. Nobody is
signed in to anything.

- An agent the tower starts and holds (`agy acp`), on what agy itself starts on: it says what it runs on, its request to run a
  command is put to him as a request for leave, his yes lets it run and his no stops it, what it says arrives, and
  a long report arrives summarized with the whole of it kept.
- One started on Gemini 4 Neon: a file it writes (`write_file`) and a file it edits (`edit_file`, one change or several)
  are put to him as requests for leave, and his yes lets each happen. (Asked for a tool that reads a web page, agy
  1.5.15 has none to offer: it reads one only through its shell or a browser of its own.)
- A session he opened himself in a terminal (here a tmux of the test's own): it reports through airband's entry in
  Antigravity's hooks file, is on the radio while its lock in `presence/` is held, says its last answer when its
  turn is over, and leaves the radio when it closes.

What agy's model says is not checked word for word: only that something it said arrived, and what it did (the
files) and its state. The words of a request for leave are the tower's, made from agy's row in the catalogue; the
card itself is checked as data (a request for leave, open, from that agent), and its words as noted below.
"""
import json, os, shutil, subprocess

import wire
from harness import Suite, Tower, until

with Suite("agy") as s:
    missing = [why for why, gone in (("no Gemini API key in GEMINI_API_KEY", not os.environ.get("GEMINI_API_KEY")), ("agy is not on the PATH", not shutil.which("agy"))) if gone]
    if missing:
        s.skip(["an agent the tower runs", "an agent on Gemini 4 Neon", "a session he opened himself"], "; ".join(missing))
        raise SystemExit(0)

    shop, barn = (os.path.realpath(s.folder("code", name)) for name in ("shop", "barn"))
    tower = Tower(s, "tower", env={})
    tower.env.pop("AIRBAND_INTERNAL", None)
    home = tower.home
    state = os.path.join(home, ".gemini", "antigravity-cli")
    os.makedirs(os.path.join(state, "cache"))
    os.makedirs(os.path.join(home, ".gemini", "config"))
    # agy's own settings in the throwaway home: the key in the environment is what it runs on, the two folders are
    # trusted, and its first-run questions have been answered, so a terminal session opens straight to its prompt
    with open(os.path.join(state, "settings.json"), "w") as f:
        json.dump({"modelProvider": "gemini", "trustedWorkspaces": [shop, barn]}, f)
    with open(os.path.join(state, "cache", "onboarding.json"), "w") as f:
        json.dump({"consumerOnboardingComplete": True, "enterpriseOnboardingComplete": True, "onboardingComplete": True}, f)
    # airband's entry in its hooks file, as `airband install` writes it (adapters/hooks.rs, Shape::Named)
    command = f'"{wire.BIN}" hook antigravity-cli --put-there-by-airband'
    ours = lambda: {"type": "command", "command": command, "timeout": 5}
    with open(os.path.join(home, ".gemini", "config", "hooks.json"), "w") as f:
        json.dump({"airband": {"SessionStart": [ours()], "PreInvocation": [ours()], "Stop": [ours()]}}, f)
    tower.settings.update(station="agy", summarizer={"kind": "gemini", "offer": "flash-lite", "key": os.environ["GEMINI_API_KEY"]}, projects={"shop": shop, "barn": barn}, launcher="antigravity-cli")
    tower.write_config(port=wire.free_port())
    os.chmod(tower.config_path, 0o600)
    # the key leaves the throwaway settings at the end, whatever happens to the folder
    s.on_end(lambda: tower.write_config(summarizer={"kind": "none"}))
    tower.start()
    TMUX = ["tmux", "-L", "airband-e2e-" + os.urandom(4).hex(), "-f", "/dev/null"]
    s.on_end(lambda: subprocess.run(TMUX + ["kill-server"], env=tower.env, capture_output=True))

    # a held agent a failed run left behind is ended the way he would end it, so its program goes with it (before
    # the tower stops: this runs first)
    def end_held():
        for a in tower.roster():
            if a.get("held"):
                tower.http("POST", wire.path("End"), {"agent": a["id"]})
    s.on_end(end_held)

    def agy(held):
        return next((a for a in tower.roster() if a.get("harness") == "antigravity-cli" and bool(a.get("held")) == held), None)

    def said_by(a):
        return [m for m in tower.messages() if a and m.get("agent") == a["id"] and not m.get("his") and not m.get("permission")]

    def cards(a):
        return [m for m in tower.messages() if a and m.get("permission") and m.get("agent") == a["id"]]

    def new_card(a, before):
        """An open request for leave from this agent that was not there before."""
        return [c for c in cards(a) if c.get("open") and c["id"] not in before]

    def idle(held):
        return lambda: (agy(held) or {}).get("state") not in (None, "working", "asking")

    def verdict(card, allow):
        return tower.utter("Allow" if allow else "Deny", re=card["id"], act={"kind": "verdict", "allow": allow}, seconds=180)

    def launching(reply):
        return (reply or {}).get("effect") if ((reply or {}).get("effect") or {}).get("effect") == "launching" else None

    def file_text(path):
        return open(path).read() if os.path.exists(path) else ""

    with s.section("An agent the tower runs (agy acp), on what agy itself starts on"):
        told = tower.utter("New agent in shop", act={"kind": "launch", "team": shop, "tool": "antigravity-cli",
                                                    "task": "Use your shell tool to run exactly this command, and nothing else: echo airband-probe > made.txt\nThen reply with exactly the word done."}, seconds=180)
        # nothing of agy has been seen on this tower yet: nothing is offered for it until an agent of its has said
        started = launching(told)
        s.check("before any agy agent has said what it can be set to, it is started on its own settings", started and started.get("model") is None and started.get("effort") is None and started.get("task"), told)
        held = s.must("it is on the radio, held", until(lambda: agy(True), 60), tower.roster())
        s.check("and says the model it runs on", until(lambda: (agy(True) or {}).get("model"), 60), agy(True))
        card = until(lambda: new_card(agy(True), set()), 120)
        # typed: waits for a request's own data on the card (its tool and what it acts on); its words are the tower's
        s.check("its request to run a command is put to him as the command itself", card and card[0]["text"] == "Wants to run `echo airband-probe > made.txt`. Allow?", card)
        s.check("nothing has run while it waits for him", not os.path.exists(os.path.join(shop, "made.txt")))
        s.must("it is a request for leave he can answer", card)
        s.check("his yes is taken as a yes", (verdict(card[0], True) or {}).get("effect") == {"effect": "leave", "allow": True})
        s.check("his yes lets it run", until(lambda: os.path.exists(os.path.join(shop, "made.txt")), 60))
        s.check("and what it says when it is done arrives (model)", until(lambda: said_by(agy(True)), 120), [m["id"] for m in tower.messages()])
        until(idle(True), 30)
        before = {c["id"] for c in cards(agy(True))}
        tower.utter("Use your shell tool to run exactly this command, and nothing else: touch denied.txt\nThen reply with exactly the word over.", to=[held["id"]], seconds=180)
        card = until(lambda: new_card(agy(True), before), 120)
        # typed: waits for a request's own data on the card (its tool and what it acts on)
        s.check("his next words are its next turn, and its next request is put to him", card and card[0]["text"] == "Wants to run `touch denied.txt`. Allow?", cards(agy(True)))
        s.must("its next request is open", card)
        s.check("his no is taken as a no", (verdict(card[0], False) or {}).get("effect") == {"effect": "leave", "allow": False})
        s.check("his no stops it: nothing ran, and its turn ends", until(idle(True), 120) and not os.path.exists(os.path.join(shop, "denied.txt")), agy(True))
        tower.utter("With no tools, write a status report of at least 180 words, in four paragraphs, on the state of a made-up online shop's checkout: what was fixed, what was tested, what is left, and end by asking whether to deploy it today.", to=[held["id"]], seconds=180)
        long = until(lambda: [m for m in said_by(agy(True)) if m.get("long")], 180)
        whole = long and (tower.http("GET", wire.path("Message", id=long[-1]["id"]))[1] or {})
        s.check("a long report it writes arrives summarized, shorter, with the whole of it kept (model)", long and whole and len(long[-1]["text"]) < len(whole.get("text", "")), [(m["id"], bool(m.get("long"))) for m in said_by(agy(True))])
        s.check("it can be ended, and it leaves the radio", tower.http("POST", wire.path("End"), {"agent": held["id"]})[1] == {} and until(lambda: agy(True) is None, 30), tower.roster())

    with s.section("An agent on Gemini 4 Neon, writing and editing files with its own tools"):
        notes = os.path.join(shop, "notes.txt")
        with open(notes, "w") as f:
            f.write("alpha\nbeta\ngamma\n")
        told = tower.utter("New agent in shop", act={"kind": "launch", "team": shop, "tool": "antigravity-cli", "model": "gemini-4-neon",
                                                    "task": "Use your file-writing tool (not the shell) to create a new file named hello.txt in the current folder containing exactly: hi there\nThen reply with exactly the word done."}, seconds=180)
        s.check("once agy has said what it runs on, an agent can be started on Gemini 4 Neon", (launching(told) or {}).get("model") == "gemini-4-neon", told)
        neon = s.must("it is on the radio, held", until(lambda: agy(True), 60), tower.roster())
        card = until(lambda: new_card(agy(True), set()), 120)
        # typed: waits for a request's own data on the card (its tool and the file it acts on)
        s.check("a file it writes is put to him as that file (write_file, its Path)", card and card[0]["text"] == f"Wants to write the file {os.path.join(shop, 'hello.txt')}. Allow?", cards(agy(True)))
        s.must("its request to write is open", card)
        verdict(card[0], True)
        s.check("his yes lets it write it", until(lambda: file_text(os.path.join(shop, "hello.txt")).strip() == "hi there", 60))
        until(idle(True), 120)
        edited = f"Wants to edit the file {notes}. Allow?"
        before = {c["id"] for c in cards(agy(True))}
        tower.utter("Use your file-editing tool (not the shell) to change the line beta to BETA in notes.txt.\nThen reply with exactly the word done.", to=[neon["id"]], seconds=180)
        card = until(lambda: new_card(agy(True), before), 120)
        # typed: waits for a request's own data on the card (its tool and the file it acts on)
        s.check("a file it edits is put to him as that file (edit_file, its Path)", card and card[0]["text"] == edited, cards(agy(True)))
        s.must("its request to edit is open", card)
        verdict(card[0], True)
        s.check("his yes lets it edit it", until(lambda: file_text(notes).split() == ["alpha", "BETA", "gamma"], 60), file_text(notes))
        until(idle(True), 120)
        before = {c["id"] for c in cards(agy(True))}
        tower.utter("Use your file-editing tool (not the shell) to change alpha to ALPHA and gamma to GAMMA in notes.txt, in one call.\nThen reply with exactly the word done.", to=[neon["id"]], seconds=180)
        # several changes to one file are the same tool, one request or one for each: each is put as that file
        put = []
        for _ in range(3):
            card = until(lambda: new_card(agy(True), before), 120)
            if not card:
                break
            before.add(card[0]["id"])
            put.append(card[0]["text"])
            verdict(card[0], True)
            if until(lambda: file_text(notes).split() == ["ALPHA", "BETA", "GAMMA"], 20):
                break
        # typed: waits for a request's own data on the card (its tool and the file it acts on)
        s.check("several changes to a file are put to him as that file", put and all(t == edited for t in put), put)
        s.check("and they are made", until(lambda: file_text(notes).split() == ["ALPHA", "BETA", "GAMMA"], 60), file_text(notes))
        # typed: waits for a request's own data on the card (its tool): each of its requests is one its row has words for
        s.check("none of its requests is put as a tool its row has no words for", not [c for c in cards(agy(True)) if not c["text"].startswith(("Wants to run `", "Wants to write the file ", "Wants to edit the file "))], [c["text"] for c in cards(agy(True))])
        tower.http("POST", wire.path("End"), {"agent": neon["id"]})
        until(lambda: agy(True) is None, 30)

    with s.section("A session he opened himself, in a terminal"):
        subprocess.run(TMUX + ["new-session", "-d", "-s", "barn", "-x", "200", "-y", "50", "-c", barn, "agy", "--model", "gemini-4-neon", "--effort", "low"], env=tower.env, check=True)
        # it is on the radio once its SessionStart hook has reported: its prompt is up
        mine = until(lambda: agy(False), 90)
        s.must("it reports in by its hooks and is on the radio", mine, tower.roster())
        callsign = mine.get("callsign")
        s.check("in its folder's team, not held", isinstance(callsign, dict) and callsign.get("project") == "barn" and not mine.get("held"), mine)
        subprocess.run(TMUX + ["send-keys", "-t", "barn", "-l", "Reply with exactly the word finished, and use no tools."], env=tower.env, check=True)
        # typed text that comes at once is read as pasted, and an Enter in a paste is a new line: Enter is pressed
        # again until its PreInvocation hook says the turn began
        began = lambda: (agy(False) or {}).get("state") == "working" or said_by(agy(False))
        for _ in range(5):
            subprocess.run(TMUX + ["send-keys", "-t", "barn", "Enter"], env=tower.env, check=True)
            if until(began, 5):
                break
        s.check("its last answer arrives when its turn is over (model)", until(lambda: said_by(agy(False)), 120), [m["id"] for m in tower.messages()])
        s.check("it says the model it runs on, as its hooks name it", (agy(False) or {}).get("model") == "gemini-4-neon-low", agy(False))
        s.check("and it is waiting for him, not working", until(idle(False), 30), agy(False))
        subprocess.run(TMUX + ["kill-server"], env=tower.env)
        s.check("when it closes it leaves the radio, though no hook said so", until(lambda: agy(False) is None, 30), tower.roster())
