"""Agents on the tower: nobody there yet, six agents as the homepage's demo has them, what a working agent is doing,
what he types at an agent's own keyboard, and teams."""
import base64, json, os, struct, threading, time, zlib

import wire
from harness import ClaudeCodeShapes, steady, until

SHAPES = ClaudeCodeShapes()
# the agents' first words: each section that needs one of them finds it by its agent's id
REFUNDS = ("The duplicate charge bug is fixed. It came from the webhook retrying a payment without checking the charge id, so I added that check, with one test for a retry inside a "
           "minute and one for a retry a day later, and all 63 payment tests pass. Refunds and an apology email for 14 double-charged customers are ready, and I would send them now. "
           "Send them, or show you first?")
RATES = "Two carriers are updated. I'll do the third one next."
LETTERS = ("I'm still holding the notice to the seller. Approval for an email to a seller has to come from you in this session, and a yes relayed to me by another session or "
           "through Airband doesn't count. Reply here in this terminal with \"send the notice\" and I'll send it.")


def png(path):
    """A picture of the run's own: nothing in the repository has to stay for it."""
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 2, 2, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(b"\x00" + b"\xff\x00\x00" * 2 + b"\x00" + b"\x00\x00\xff" * 2)) + chunk(b"IEND", b""))


def transcript_lines(*records):
    return "".join(json.dumps(r) + "\n" for r in records)


def tool_step(tool, given, effort=None, model=True):
    """A step Claude Code took, as its transcript writes it (the fixture's own line, changed only where it is about)."""
    r = SHAPES.record("assistant")
    r["message"]["content"] = [{"type": "tool_use", "name": tool, "input": given}]
    if effort:
        r["effort"] = effort
    else:
        r.pop("effort", None)
    if not model:
        r["message"].pop("model", None)
    return r


def nobody(e):
    s = e.s
    with s.section("Nobody is there yet"):
        r = e.report("early", "orders", None, "permission", "run something", harness_id="script", deliver=False, timeout=20)
        s.check("with no radio there, a permission request comes straight back unanswered (exit 2)", r.returncode == 2, r.returncode)
        e.report("early", "orders", None, "signoff", harness_id="script", deliver=False)


def six(e):
    s = e.s
    with s.section("Six agents: two teams of two, two teams of one"):
        e.shot = os.path.join(e.projects, "catalog", "screenshot.png")
        png(e.shot)
        e.report("page", "catalog", "catalog part page", "show", e.shot)
        e.report("page", "catalog", "catalog part page", "said", "Part page B is built and the tests pass. One screenshot attached.")
        e.report("import", "catalog", "catalog import", "said", "Imported 1,240 parts from the new supplier. All tests pass.")
        e.report("rates", "logistics", "logistics rates", "said", RATES)
        e.report("refunds", "orders", "orders refunds", "said", REFUNDS)
        e.report("payouts", "payouts", "payouts schedule", "said", "The weekly payout summary email for sellers is built and checked. Preview: https://claude.ai/artifact/abc123 Should it go out on Mondays or Fridays?")
        e.report("letters", "letters", "letters seller notice", "said", LETTERS)
        e.report("import", "catalog", "catalog import", "working")
        for _ in range(3):
            e.event({"id": "import", "harness": "claude-code"}, {"type": "subagent", "what": "map columns"})
        f = e.feed()
        who = e.roster(f)
        s.must("sessions are called what he named them", set(who) == {"catalog part page", "catalog import", "logistics rates", "orders refunds", "payouts schedule", "letters seller notice"}, sorted(who))
        # each check on what the model made of one message is tried again on the same message, asked the way the
        # tower asks (`airband triage --json`), and passes on two tries of three (`Suite.judged`)
        again = lambda message, ok: lambda: (lambda t: (bool(t) and ok(t), t))(e.tower.triage(message))
        own = e.by("letters", f)
        own_ok = lambda m: m.get("kind") == "needs-you" and m.get("own_session") is True and not m.get("options")
        s.judged("a question the agent will take only in its own session is marked so, with no buttons (model)", (bool(own) and own_ok(own), own), again(LETTERS, own_ok))
        s.check("two agents share the catalog team", who["catalog part page"]["group"] == who["catalog import"]["group"] == "catalog")
        e.q = q = e.by("refunds", f)
        s.check("the question is open", q and q["open"], q)
        asks = lambda m: m.get("kind") == "needs-you" and len(m.get("options") or []) >= 2
        s.judged("a question is found, with its answers as buttons (model)", (bool(q) and asks(q), q), again(REFUNDS, asks))
        marked = lambda m: m.get("recommended") == 0
        s.judged("the answer the agent itself recommended is marked (model)", (bool(q) and marked(q), q and q.get("recommended")), again(REFUNDS, marked))
        # what it is cut to is the model's to word: its length, that it is marked as having more, and that it ends on
        # the question are checked, never which words it kept. The feed's line is the tower's `say`, its `long` the
        # model's `cut`.
        cut = lambda text, more: len(text) < 330 and more and text.rstrip().endswith("?")
        s.judged("a long message that reports and then asks is cut to its news and, last, the question (model)", (bool(q) and cut(q["text"], q["long"]), q and (len(q["text"]), q["long"], q["text"])),
                 again(REFUNDS, lambda m: cut(m.get("say", ""), m.get("cut"))))
        st = e.by("rates", f)
        s.check("an agent that stopped part way is shown as stalled", st and (st.get("kind") != "stalled" or who["logistics rates"]["state"] == "stalled"), st and st.get("kind"))
        s.judged("an agent that stopped part way is seen as stalled (model)", (bool(st) and st.get("kind") == "stalled", st and st.get("kind")), again(RATES, lambda m: m.get("kind") == "stalled"))
        s.check("states: working, asking, idle", (who["catalog import"]["state"], who["orders refunds"]["state"], who["catalog part page"]["state"]) == ("working", "asking", "idle"),
                [(k, v["state"]) for k, v in who.items()])
        s.check("subagents are counted", who["catalog import"]["subagents"] == 3)
        e.p = p = next((m for m in reversed(f["messages"]) if m.get("agent") == "page" and m.get("pictures")), None)
        pic = p and p.get("pictures")
        s.check("a picture the agent sent comes with its message", bool(pic), e.by("page", f))
        if pic:
            code, part = e.http("GET", f"{wire.path('Picture', id=pic[0]['id'])}?from=0")
            s.check("the picture can be fetched, as a JPEG", code == 200 and base64.b64decode(part["data"])[:2] == b"\xff\xd8")
        a = e.by("payouts", f)
        s.check("a link the agent wrote is kept beside the short text", a and [l["address"] for l in a.get("links", [])] == ["https://claude.ai/artifact/abc123"], a and a.get("links"))
        s.check("the tower offers the quick messages, his own last", [x["label"] for x in f["quick"]][-1] == "Make no mistakes" and len(f["quick"]) == 7)


def doing(e):
    s = e.s
    with s.section("What a working agent is doing"):
        e.report("import", "catalog", "catalog import", "doing", "Mapping the Northway columns")
        seen = e.feed()
        s.check("a harness can say what its agent is doing, and the roster carries it", e.agent("import", seen).get("doing") == "Mapping the Northway columns" and "doing" not in e.agent("page", seen), e.agent("import", seen))
        # a radio waiting on the feed is answered when it changes: well before its wait of 20 s, or not at all (the
        # request gives up at 10)
        threading.Thread(target=lambda: e.report("import", "catalog", "catalog import", "doing", "Running the import tests")).start()
        code, later = e.http("GET", f"{wire.path('Feed')}?since={seen['rev']}&roster={seen['roster_rev']}&wait=20", timeout=10)
        s.check("a radio waiting on the feed hears of it at once, with no message changed", code == 200 and e.agent("import", later).get("doing") == "Running the import tests" and not later["messages"], (code, later))
        # a Claude Code session is asked through its transcript, with no hook on each step
        e.transcript = transcript = os.path.join(e.s.work, "session.jsonl")
        human = SHAPES.record("user")
        human["message"]["content"] = "run the payments tests, and tell me which ones are slow"
        human["uuid"] = "11111111-aaaa-4bbb-8ccc-000000000001"
        # said now: what he typed before the session was watched is not his news
        stamp = lambda: time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime())
        human["timestamp"] = stamp()
        # what the tower itself passed on reaches the transcript as from a peer
        peer = {**SHAPES.record("user"), "uuid": "11111111-aaaa-4bbb-8ccc-000000000002", "timestamp": stamp(), "origin": {"kind": "peer", "from": "uds:/tmp/x.sock"}}
        peer["message"]["content"] = "Message from the phone, sent through Airband: passed on by the tower"
        with open(transcript, "w") as f:
            f.write(transcript_lines(human, peer, tool_step("Read", {"file_path": "/x/orders/webhook.ts"}, "medium"),
                                     tool_step("Bash", {"command": "npm test -- payments", "description": "Run the payments tests"}, "high")))
        e.session("tr", "orders", {"type": "working"}, "orders webhook")
        asked = until(lambda: (lambda a: a if a.get("doing") and a.get("model") else None)(e.agent("tr")), 6, 0.5) or e.agent("tr")
        s.check("a Claude Code session's latest step is read from the end of its transcript", asked.get("doing") == "Run the payments tests", asked)
        s.check("and the model and thinking level it runs on", asked.get("model") == "Opus 4.7" and asked.get("effort") == "high", asked)
        # one whose transcript names no model or effort: its step is read all the same
        bare = os.path.join(e.s.work, "bare.jsonl")
        with open(bare, "w") as f:
            f.write(transcript_lines(tool_step("Read", {"file_path": "/x/orders/webhook.ts"}, model=False), tool_step("Bash", {"command": "npm test -- refunds", "description": "Run the refund tests"}, model=False)))
        e.event({"id": "tr-again", "harness": "claude-code", "cwd": e.folder("orders"), "title": "orders refund tests", "meta": {"transcript": bare}}, {"type": "working"})
        again = until(lambda: (lambda a: a if a.get("doing") else None)(e.agent("tr-again")), 6, 0.5) or e.agent("tr-again")
        s.check("and from one whose transcript names no model, its latest step all the same", again.get("doing") == "Run the refund tests", again)
        e.event({"id": "tr-again", "harness": "claude-code"}, {"type": "signoff"})
        e.report("import", "catalog", "catalog import", "said", "Imported 1,240 parts from the new supplier. All tests pass.")
        s.check("once it has spoken it is no longer doing anything", "doing" not in e.agent("import"))
        e.report("import", "catalog", "catalog import", "working")


def keyboard(e):
    s = e.s
    with s.section("What he types at an agent's own keyboard"):
        asked = "run the payments tests, and tell me which ones are slow"
        typed = until(lambda: e.his(asked), 6) or []
        webhook = e.agent("tr").get("parts", {}).get("number")
        s.check("it is in the chat, in his words, as said to that agent", len(typed) == 1 and typed[0]["to"] == [webhook], (typed, webhook))
        s.check("what the tower itself passed on is not taken for something he typed", not [m for m in e.feed()["messages"] if m.get("his") and m["text"] != asked], [m["text"] for m in e.feed()["messages"] if m.get("his")])
        queued = SHAPES.record("attachment")
        queued["uuid"] = "11111111-aaaa-4bbb-8ccc-000000000003"
        queued["attachment"] = {**queued["attachment"], "prompt": [{"type": "text", "text": "also check the refund webhook"}], "source_uuid": "11111111-aaaa-4bbb-8ccc-0000000000q3",
                                "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime())}
        with open(e.transcript, "a") as f:
            f.write(transcript_lines(queued))
        e.session("tr", "orders", {"type": "working"}, "orders webhook")
        e.session("tr", "orders", {"type": "working"}, "orders webhook")
        once = lambda: len(e.his("also check the refund webhook")) == 1 and len(e.his(asked)) == 1
        s.check("something he sends while it is working is added too, and nothing is added twice", until(once, 6) and steady(once, 2), (e.his("also check the refund webhook"), e.his(asked)))


def teams(e):
    s = e.s
    with s.section("Teams"):
        # a team is sent by its id; a new one by the name he gave it
        team_of = lambda name: next(a["team"] for a in e.roster().values() if a["group"] == name)
        new = lambda name: {"new": {"name": name}}
        move = lambda agent, to: e.http("POST", wire.path("Team"), {"agent": agent, "to": to})[1] or {}
        asked = "run the payments tests, and tell me which ones are slow"
        moved = move("tr", new("Payouts"))
        s.check("he can move an agent to another team, and a name he gave it goes with it", e.called(moved.get("callsign")) == "payouts webhook" and moved.get("team") == team_of("payouts") and e.roster()["payouts webhook"]["group"] == "payouts", moved)
        s.check("what he said to it is now shown as said to it under its new name", [m["to"] for m in e.his(asked)] == [[e.agent("tr")["parts"]["number"]]], e.his(asked))
        moved = move("tr", new("returns"))
        f = e.feed()
        s.check("a team that was not there is made by moving an agent into it", e.called(moved.get("callsign")) == "returns webhook" and e.roster(f)["returns webhook"]["group"] == "returns", moved)
        s.check("the tower gives no colours: the phone chooses them, across every computer", "colours" not in f, list(f))
        e.session("tr", "orders", {"type": "working"}, "orders hooks")
        s.check("renamed afterwards, it stays in the team he put it in", "returns hooks" in e.roster(), list(e.roster()))
        e.session("nb", "orders", {"type": "working"})
        was = [c for c, a in e.roster().items() if a["id"] == "nb"]
        moved = move("nb", {"team": {"id": team_of("catalog")}})
        s.check("one known only by a number takes the next free number in its new team", was == ["orders one"] and e.called(moved.get("callsign")) == "catalog one", (was, moved))
        refused = [move("nb", new("  ")), move("nb", {"team": {"id": "catalog"}}), move("nobody", {"team": {"id": team_of("catalog")}})]
        # by its refusal and that nothing moved; which kind of refusal each is waits for the tower's typed errors
        s.check("a team with no name, one that is not there, or an agent that has gone, is refused, and nothing moves",
                all(wire.refusal(r) for r in refused) and e.agent("nb")["group"] == "catalog", refused)
        e.session("nb", "orders", {"type": "signoff"})
        e.session("tr", "orders", {"type": "signoff"})
        # opened in the catalog folder, but every step it takes is in the logistics project
        stock, there = os.path.join(e.s.work, "stock.jsonl"), e.folder("logistics")
        with open(stock, "w") as f:
            f.write(transcript_lines(*(tool_step(tool, given, "high") for tool, given in [
                ("Read", {"file_path": f"{there}/src/rates.ts"}), ("Edit", {"file_path": f"{there}/src/rates.ts"}), ("Edit", {"file_path": f"{there}/src/zones.ts"}),
                ("Bash", {"command": f"cd {there} && npm test -- rates", "description": "Run the rate tests"}), ("Edit", {"file_path": f"{there}/test/rates.test.ts"})])))
        e.session("st", "catalog", {"type": "working"}, record=stock)
        e.session("st", "catalog", {"type": "said", "text": "The carrier rate table now reads the new zone prices, and the rate tests pass."}, record=stock)
        placed = until(lambda: (lambda a: a if a.get("group") == "logistics" else None)(e.agent("st")), 60, 1) or e.agent("st")
        s.check("an agent opened in one project and working in another is moved to that team by the tower (model)", placed.get("group") == "logistics", placed)
        now = e.called(e.agent("st").get("parts"))
        noted = [m for m in e.feed()["messages"] if m.get("note") == "moved" and m["from"] == now]
        s.check("and the chat says so in airband's own note, under the name it has now", noted, [(m["from"], m.get("note")) for m in e.feed()["messages"]][-4:])
        move("st", {"team": {"id": team_of("catalog")}})
        for _ in range(2):
            e.session("st", "catalog", {"type": "working"}, record=stock)
            e.session("st", "catalog", {"type": "said", "text": "The zone prices for the two new carriers are in as well."}, record=stock)
        s.check("one he has placed himself stays where he put it", steady(lambda: e.agent("st").get("group") == "catalog", 12), e.agent("st"))
        e.session("st", "catalog", {"type": "signoff"})
