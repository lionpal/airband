"""What comes later: an answer to something said a while back, reading aloud on a call, what he says and what came
of it, and whether he is there."""
import os, sqlite3, time

import wire
from e2e_parts.fixture import sent_to
from harness import Stop, until

EMAIL = "The export is ready. Should I also email it to the accountant?"
ARCHIVE = "Emailed. One more thing: the archive is 40 GB. Should I delete exports older than a year?"


def late(e):
    s = e.s
    with s.section("An answer that comes late"):
        os.makedirs(e.folder("late"), exist_ok=True)
        e.report("late1", "late", "late", "checkin")
        e.report("late1", "late", "late", "said", EMAIL)
        # what each says is read by the model in turn: wait until this many of the agent's lines have been read
        read = lambda n: until(lambda: (lambda ms: ms[-1] if len(ms) >= n and ms[-1].get("kind") else None)([m for m in e.feed()["messages"] if m.get("agent") == "late1"]), 60, 0.5)
        q = read(1)
        s.must("its question has been read", q)
        told = e.said("Yes", re=q["id"])
        handed = e.lines(e.handed("late1")[-1]) if e.handed("late1") else []
        # nothing is carried with it: the line in front, and his word
        s.check("an answer to the last thing an agent said goes as he said it", sent_to(told) == ["late1"] and len(handed) == 2 and handed[-1] == "Yes", handed)
        e.report("late1", "late", "late", "said", ARCHIVE)
        q2 = read(2)
        s.must("its second question has been read", q2)
        e.report("late1", "late", "late", "said", "Separately, I finished renaming the columns in the export and all the tests pass.")
        s.must("and what it said after it", read(3))
        n = len(e.handed("late1"))
        told = e.said("Yes", re=q2["id"])
        handed = e.lines(e.handed("late1")[-1]) if len(e.handed("late1")) > n else []
        # the question it has spoken past is carried with his answer: more than the line in front and his word
        s.check("an answer to a question the agent has since spoken past takes the question with it", sent_to(told) == ["late1"] and "Yes" in handed and len(handed) > 2, handed)


def aloud(e):
    s = e.s
    with s.section("Reading aloud"):
        # a second radio turns reading aloud on; everything it is handed here it says it heard, until told otherwise
        def read_next(joined=False, radio="reader", query=""):
            q = "&".join(x for x in ("joined=true" if joined else "", query) if x)
            return e.http("GET", wire.path("Next") + (f"?{q}" if q else ""), radio=radio, timeout=40)

        def heard(t, radio="reader"):
            e.http("POST", wire.path("Heard"), {"id": t["id"]}, radio=radio)
            e.http("POST", wire.path("Ready"), {}, radio=radio)

        def read_until(agent, joined=False):
            for n in range(12):
                status, t = read_next(joined and n == 0)
                if status != 200 or t is None:
                    return None
                if t["agent"] == agent:
                    return t
                heard(t)
        trail = lambda: e.status().get("aloud", [])
        changed = lambda line, frm, to: any(c["line"] == line and c["from"].get("state") == frm and c["to"].get("state") == to for c in trail())
        os.makedirs(e.folder("solo"), exist_ok=True)
        e.report("solo", "solo", "solo run", "said", "The nightly export finished. 412 rows are in the warehouse table and the old file is archived.")
        e.report("solo", "solo", "solo run", "signoff")
        gone = read_until("solo", joined=True)
        s.check("a report is read out even though its agent has since gone (model)", gone and gone["words"].strip(), gone)
        if gone:
            heard(gone)
        e.report("solo2", "solo", "solo second", "said", "The price list is rebuilt: 88 parts changed price and none failed.")
        silent = read_until("solo2")
        s.check("the next report is handed over in its turn (model)", silent and silent["words"].strip(), silent)
        if silent:
            why = "the test made no sound"
            e.http("POST", wire.path("Unheard"), {"id": silent["id"], "why": why}, radio="reader")
            waiting = e.status().get("pending", [])
            s.check("a report that made no sound stays waiting to be read", any(p["callsign"] == silent["callsign"] for p in waiting), waiting)
            # what a phone sends is never written in the log, and nor is the agent's name: these read the log only
            # to see that his radio's words and the agent's name are not in it
            with open(e.tower.logfile) as f:
                logged = f.read()
            s.check("and the tower keeps none of the radio's words, nor the agent's name, in its log", why not in logged and "solo second" not in logged)
            s.check("its place in the queue is on record: handed over, then back to waiting", changed(silent["id"], "handed", "waiting"), trail())
            # another radio takes it, and the answer that carried it is lost on the way: asking again, saying what it
            # last got, gets the same one at once (well before the two minutes it would otherwise wait: the request
            # gives up at ten seconds)
            lost = read_next(True, "reader2", "have=")
            again = e.http("GET", wire.path("Next") + "?have=", radio="reader2", timeout=10)
            s.check("a transmission whose answer was lost is handed over again when the radio says what it last got",
                    lost[0] == 200 and again[0] == 200 and (again[1] or {}).get("id") == (lost[1] or {}).get("id") == silent["id"], (lost, again))
            heard(silent, "reader2")
            status = e.status()
            s.check("once heard it is out of the queue and on record as heard", not any(p["callsign"] == silent["callsign"] for p in status["pending"])
                    and any(c["line"] == silent["id"] and c["to"] == {**c["to"], "state": "heard", "radio": "reader2"} for c in status["aloud"]), status["aloud"])
        # something newer from the same agent takes the place of what it said before, and that is written down too
        e.report("solo3", "solo", "solo third", "said", "The first batch of 40 invoices is filed.")
        e.report("solo3", "solo", "solo third", "said", "All 120 invoices are filed and the totals match the ledger.")
        replaced = e.by("solo3", newest=False)
        superseded = lambda: replaced and any(c["line"] == replaced["id"] and c["from"].get("state") == "waiting" and c["to"].get("state") == "dropped" and c["to"].get("why") == "superseded" for c in trail())
        s.check("an unheard report replaced by a newer one leaves the queue with its reason on record", until(superseded, 10), (replaced, trail()))
        missed = replaced and e.message(replaced["id"])
        s.check("the line he missed while he was listening says so in the chat, with the reason", missed and missed.get("not_read") == "superseded", missed)


def saying(e):
    s = e.s
    with s.section("Saying something"):
        # The tower answers at once that it has what he said. What came of it is told in the feed of the radio that
        # said it, under the id it was said with, and to anyone who asks again.
        before = len(e.handed("solo3"))
        mine = os.urandom(6).hex()
        rev = e.feed()["rev"]
        words = "the invoices: file the March ones too"
        code, took = e.http("POST", wire.path("Utterance"), {"text": words, "id": mine})
        s.check("what he says is taken at once, before a model has read it", code == 200 and took == {"state": "taken"}, (code, took))
        code, again = e.http("POST", wire.path("Utterance"), {"text": words, "id": mine})
        s.check("asked after while it is being answered, it is still only taken", again == {"state": "taken"}, again)
        seen, told = rev, None
        for _ in range(100):
            f = e.feed(seen, query="&wait=5")
            told = next((a for a in f.get("answers", []) if a["id"] == mine), None)
            if told:
                break
            seen = f.get("rev", seen)
        s.check("what came of it arrives in his radio's feed, under its id", told and told["state"] == "answered" and "say" in told["reply"], told)
        other = e.feed(rev, radio="desk")
        s.check("and in no other radio's", not other.get("answers"), other.get("answers"))
        code, later = e.http("POST", wire.path("Utterance"), {"text": words, "id": mine})
        s.check("asking again says the same, and nothing is delivered twice", (later or {}).get("state") == "answered" and told and later["reply"] == told["reply"] and len(e.handed("solo3")) - before <= 1, (later, told))
        answered = [u for u in e.status().get("utterances", []) if u["id"] == mine]
        s.check("everything he says is on the tower's record, with its id, its radio and how it came", answered and answered[0]["radio"] == "e2e" and answered[0]["via"] == "straight", answered)
        s.check("something said with no id is refused", e.http("POST", wire.path("Utterance"), {"text": "@solo3 thanks"})[0] in (400, 422))
        # a tower that stopped part way through answering: the id is in its database with no answer, and nothing in
        # this tower is answering it. It is taken up again, with no wait.
        stopped = os.urandom(6).hex()
        db = sqlite3.connect(os.path.join(e.home, ".airband", "airband.db"), timeout=10)
        try:
            db.execute("insert into receipts (id, at) values (?, ?)", (stopped, int(time.time() * 1000)))
            db.commit()
        finally:
            db.close()
        before = len(e.handed("solo3"))
        body = {"text": "@solo3 and again", "id": stopped}
        took = until(lambda: (lambda t: t if (t or {}).get("state") == "answered" else None)(e.http("POST", wire.path("Utterance"), body)[1]), 10)
        s.check("something an earlier tower took and never answered is answered by this one, once", took and sent_to(took["reply"]) == ["solo3"] and len(e.handed("solo3")) - before == 1, (took, e.handed("solo3")[before:]))


def presence(e):
    s = e.s
    with s.section("Whether he is there"):
        # a radio says where it stands; the tower does not work it out from what the radio asks for
        radios = lambda: e.status().get("radios", [])
        s.check("a radio that says it is on a call is on one", "reader2" in radios(), radios())
        e.stands["reader2"] = {"on_call": False, "showing_chat": False}
        e.http("POST", wire.path("Presence"), e.stands["reader2"], radio="reader2")
        s.check("and is off it the moment it says so, not a minute later", "reader2" not in radios(), radios())
        e.stands["quiet"] = {"on_call": False, "showing_chat": False}
        quiet = e.http("GET", wire.path("Next"), radio="quiet", timeout=40)
        s.check("asking for something to read does not put a radio on a call that says it is not on one", quiet == (200, None) and "quiet" not in radios(), (quiet, radios()))
