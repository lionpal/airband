#!/usr/bin/env python3
"""End to end: a real tower, real model calls, pretend agents, and (with --claude) real Claude Code sessions.

It starts a tower in a throwaway home on its own port, puts six agents on it the way the homepage's demo has
them (two teams with two agents each, two teams with one), and goes through everything a radio can do, checking
each result. Nothing here touches the real tower or its files.

    CARGO_TARGET_DIR=target/stand-ins cargo build --release --features airband-cli/stand-ins && CARGO_TARGET_DIR=target/stand-ins tools/e2e.py
                                                     about two minutes, some dozens of small model calls (built in a
                                                     folder of its own, never where the README installs from)
    tools/e2e.py --local                             the same, with the model the tower runs itself doing the reading
    tools/e2e.py --claude                            also asks a real `claude -p` session for permission, a real
                                                     interactive one in tmux (Allow and Deny from the phone), and one
                                                     in auto mode that blocks a request by itself, left unanswered
                                                     (a few minutes more)
    tools/e2e.py --gemini                            the same, with Gemini as the model that reads everything

Each section is a module of tools/e2e_parts over one fixture (e2e_parts/fixture.py). Checks that depend on a model's
judgement (what kind a message is, who an untagged reply is for) can fail now and then for that reason alone; they
are marked (model). What a model wrote is checked for its shape (its kind, its length, that it is there), never for
which words it chose.
"""
import sys

import wire
from e2e_parts import accounts, agents, answering, claude, later, permission
from e2e_parts.fixture import E, on_mac
from harness import Suite, until

wire.require_stand_ins()

with Suite("e2e") as s:
    e = E(s, sys.argv[1:])
    e.tower.start()
    if "--local" in e.args:
        # the tower fetches the program that runs the model, then loads the model: minutes the first time. Until
        # it is ready a message is given as written, which is right, and not what is being checked here
        print("Waiting for the tower's own model to be ready")
        s.must("the tower's own model is ready within twenty minutes", until(lambda: e.status().get("local_model") in ("ready", "failed"), 1200, 2) and e.status().get("local_model") == "ready", e.status().get("local_model"))
    agents.nobody(e)
    agents.six(e)
    agents.doing(e)
    agents.keyboard(e)
    agents.teams(e)
    answering.answering(e)
    answering.attaching(e)
    answering.poke(e)
    answering.new_agents(e)
    answering.reading(e)
    permission.permission(e)
    permission.names(e)
    permission.access(e)
    if on_mac():
        accounts.accounts(e)
    else:
        s.skip(["the accounts checks"], "they need macOS's keychain")
    claude.claude(e)
    later.late(e)
    later.aloud(e)
    later.saying(e)
    later.presence(e)
