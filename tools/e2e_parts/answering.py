"""His answers: who they reach, a team or an agent named, another computer's agents, a quick message, files sent
with them, a poke, and new agents he starts by saying so."""
import base64, os, shutil, subprocess

import wire
from e2e_parts.fixture import FROM_PHONE, effect, launching, sent_to
from harness import Stop


def answering(e):
    s = e.s
    with s.section("Answering"):
        q, p = getattr(e, "q", None), getattr(e, "p", None)
        s.must("the question and the picture this part answers are there", q and p, (q, p))
        last = lambda agent: e.lines(e.handed(agent)[-1]) if e.handed(agent) else []
        told = e.said("Send", re=q["id"])
        s.check("a tapped answer goes to the agent that asked", sent_to(told) == ["refunds"] and last("refunds")[-1:] == ["Send"], (told, last("refunds")))
        s.check("and the question is no longer open", q["id"] not in e.feed()["open"])
        s.check("words about one agent's work reach it, past its teammate (model)", sent_to(e.said("make the photo on the part page bigger")) == ["page"], last("page"))
        s.check("a follow-up with nobody named goes to the same agent (model)", sent_to(e.said("and keep the price next to it")) == ["page"])
        s.check("words about another team's work reach that team (model)", sent_to(e.said("send the payout email on Fridays")) == ["payouts"])
        s.check("an agent named by the two letters his phone shows for it gets it (model)", sent_to(e.said("C I, run the import again with the new supplier file")) == ["import"])
        s.check("a team named alone narrows it to that team, and the work decides which of its agents (model)", sent_to(e.said("to catalog. how is the supplier import going, did all the parts come in")) == ["import"])
        handed = last("page")
        s.check("what an agent gets is his words with one line in front and nothing after", len(handed) == 2 and handed[1] == "and keep the price next to it" and handed[0] == FROM_PHONE, handed)
        # what his phone adds when he is paired with a second computer: the agents he can see that this tower does not have
        there = [{"id": "w1", "callsign": "warehouse stock", "badge": "WS", "group": "warehouse", "team": "t-warehouse", "said": "Counted the shelves in bay 4: 212 units, 9 short of what the system says.", "ago": 40}]
        ours = ("page", "import", "rates", "refunds", "payouts")
        before = {a: len(e.handed(a)) for a in ours}
        told = e.said("recount bay 4 and tell me which units are missing", others=there)
        s.check("words about the work of an agent on another computer are handed back for that computer (model)", told.get("elsewhere") == "w1" and not told.get("effect") and {a: len(e.handed(a)) for a in ours} == before, told)
        told = e.said("make the photo on the part page a bit smaller again", others=there)
        s.check("and words about this computer's work still go to its own agent (model)", sent_to(told) == ["page"] and not told.get("elsewhere"), told)
        before = {a: len(e.handed(a)) for a in ours}
        unsure = e.said("hm, what about the other thing", others=there)
        s.check("when it cannot tell, it says who it might be for, to tap, and delivers nothing (model)", len(unsure.get("ask", [])) >= 2 and not unsure.get("effect") and {a: len(e.handed(a)) for a in ours} == before, unsure)
        s.check("the question it asks back has an id, for his next words to answer", bool(unsure.get("question")), unsure)
        n = len(e.handed("page"))
        told = e.said("@catalogpartpage never mind")
        s.check("a tag that does not answer the question by its id sends only what it says", sent_to(told) == ["page"] and len(e.handed("page")) == n + 1
                and "hm, what about the other thing" not in last("page"), last("page"))
        unsure = e.said("hm, what about the other thing", others=there)
        told = e.said("@catalogpartpage", answers=unsure.get("question"))
        s.check("a tag that answers it by its id sends the words it was holding", sent_to(told) == ["page"] and "hm, what about the other thing" in last("page"), last("page"))
        voice = wire.path("Next").rsplit("/", 1)[0]
        s.check("the computer has no voice and no ears: it makes no speech, hands out no listening pass and takes no recording",
                e.http("GET", f"{voice}/speech/x")[0] == 404 and e.http("GET", f"{voice}/ears")[0] == 404 and e.http("POST", f"{voice}/hear", {"clip": "c", "data": "", "samples": 0, "last": True})[0] in (404, 405) and "listens" not in e.feed())
        asked = e.http("GET", f"{wire.path('Message', id=q['id'])}?form=spoken&part=asked")[1] or {}
        now = e.message(q["id"]) or {}
        # read by its typed parts: who asks (said as the chat names it: "refunds" is the same either way) and the line
        parts = asked.get("asked") or {}
        s.check("a question read out before he answers is its chat line with only who asks in front, as a call reads it",
                parts.get("words") == now.get("text", "?") and parts.get("from") == now.get("from", "?"), (asked, now.get("from"), now.get("text")))
        s.check("a tag for a team reaches every agent in it", sent_to(e.said("@catalog commit what you have")) == ["import", "page"])
        told = e.said("Send me a picture of the result.", label="Screenshot", re=p["id"])
        s.check("a quick message sends the whole instruction and shows its label", sent_to(told) == ["page"] and last("page")[-1:] == ["Send me a picture of the result."] and e.his("Screenshot"), (told, last("page")))


def attaching(e):
    s = e.s
    with s.section("Attaching a photo and a video"):
        p = getattr(e, "p", None)
        s.must("the picture's message this part answers is there", p)
        last = lambda agent: e.handed(agent)[-1] if e.handed(agent) else ""

        def attach(path, name):
            with open(path, "rb") as f:
                raw = f.read()
            ident, at = os.urandom(8).hex(), 0
            while True:
                piece = raw[at:at + 90_000]
                code, r = e.http("POST", wire.path("Attachment"), {"id": ident, "name": name, "from": at, "data": base64.b64encode(piece).decode(), "total": len(raw)})
                if code != 200 or "next" not in (r or {}):
                    raise Stop(f"a part of {name} was taken ({code})")
                at = r["next"]
                if at >= len(raw):
                    return ident
        photo = attach(e.shot, "../../Photo 1.png")
        kept = os.path.join(e.home, ".airband", "attachments", photo, "Photo-1.png")
        with open(kept, "rb") as a, open(e.shot, "rb") as b:
            s.check("a photo sent in parts is kept whole, under a safe name, in the tower's own folder", a.read() == b.read())
        told = e.said("make the header look like this", re=p["id"], attachments=[photo])
        s.check("with it, his words reach the agent along with where the file is", sent_to(told) == ["page"] and os.path.join(".airband", "attachments", photo, "Photo-1.png") in last("page"), last("page")[-300:])
        mine = e.his("make the header look like this")
        s.check("and his message in the chat shows the photo, without the file path", mine and mine[-1].get("pictures"), mine)
        s.check("a part that runs past the end of its file is refused", wire.refusal(e.http("POST", wire.path("Attachment"), {"id": os.urandom(8).hex(), "name": "x.png", "from": 500, "data": base64.b64encode(b"x" * 20).decode(), "total": 510})[1]))
        # the tower takes a file's parts in any order: here the last first
        raw, ident = os.urandom(200_000), os.urandom(8).hex()
        pieces = [(at, raw[at:at + 90_000]) for at in range(0, len(raw), 90_000)]
        answers = [e.http("POST", wire.path("Attachment"), {"id": ident, "name": "blob.bin", "from": at, "data": base64.b64encode(piece).decode(), "total": len(raw)})[1] or {} for at, piece in reversed(pieces)]
        with open(os.path.join(e.home, ".airband", "attachments", ident, "blob.bin"), "rb") as f:
            s.check("a file's parts can arrive in any order and are put together whole", answers[-1].get("next") == len(raw) and f.read() == raw, [a.get("next") for a in answers])
        if not shutil.which("ffmpeg"):
            return s.skip(["a video goes too, and with nothing said the agent is asked to look at it", "with a frame from each second pulled out for the agent to look at", "his message in the chat shows the video's first frame, and says where the video is", "the phone can fetch the video itself, in parts, to play it", "a file that is not a video is not served as one"], "ffmpeg is not installed")
        clip = os.path.join(e.s.work, "clip.mp4")
        subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=duration=3:size=320x240:rate=10", "-pix_fmt", "yuv420p", clip], check=True)
        video = attach(clip, "clip.mp4")
        told = e.said("", re=p["id"], attachments=[video])
        s.check("a video goes too, and with nothing said the agent is asked to look at it", sent_to(told) == ["page"] and os.path.join(".airband", "attachments", video, "clip.mp4") in last("page"), last("page")[-400:])
        frames = os.path.join(e.home, ".airband", "attachments", video, "frames")
        s.check("with a frame from each second pulled out for the agent to look at", len(os.listdir(frames)) == 3 and os.path.join(".airband", "attachments", video, "frames") in last("page"))
        shown = [pic for m in e.feed()["messages"] if m.get("his") for pic in m.get("pictures") or [] if (pic.get("video") or {}).get("id") == video]
        s.check("his message in the chat shows the video's first frame, and says where the video is", len(shown) == 1 and shown[0]["video"]["bytes"] == os.path.getsize(clip), shown)
        got, at, code = b"", 0, None
        while True:
            code, r = e.http("GET", wire.path("Video", id=video) + f"?from={at}")
            if code != 200 or "data" not in (r or {}):
                break
            got, at = got + base64.b64decode(r["data"]), r["next"]
            if r["done"]:
                break
        with open(clip, "rb") as f:
            s.check("the phone can fetch the video itself, in parts, to play it", got == f.read(), code)
        s.check("a file that is not a video is not served as one", wire.refusal(e.http("GET", wire.path("Video", id=photo))[1]) == "gone")


def poke(e):
    s = e.s
    with s.section("Poke"):
        before = len(e.handed("import"))
        told = e.said("Keep going.", act={"kind": "control", "control": "poke"})
        s.check("a poke sets the stalled agent going, and only it", sent_to(told) == ["rates"] and e.lines(e.handed("rates")[-1])[-1] == "Keep going." and len(e.handed("import")) == before, told)
        s.check("with nobody stalled, a poke says so", effect(e.said("Keep going.", act={"kind": "control", "control": "poke"})) == "nobody_stopped")


def launched(e, project):
    path = os.path.join(e.folder(project), "launched.txt")
    with open(path) as f:
        return f.read().split("\n")


def new_agents(e):
    s = e.s
    with s.section("A new idea, with no project named"):
        told = e.said("new idea: check carrier prices every night and switch to whichever is cheapest")
        s.check("it starts in the team it belongs to (model)", launching(told) == ("logistics", None, None) and os.path.exists(os.path.join(e.folder("logistics"), "launched.txt")), told)
        s.check("an ordinary reply that starts with \"new\" is not taken for one", launching(e.said("new numbers look fine")) is None)
    with s.section("A new agent on a model he names, for something to look into"):
        task = "investigate why refunds for double-charged customers sometimes fail, and what it would take to fix"
        # the task the model wrote for the agent is its own words: that there is one is checked, never which
        told = e.said("Hey, with Fable high, " + task)
        s.check("\"with fable high, …\" starts one on that model at that effort, where it belongs (model)", launching(told) == ("orders", "fable-id", "high")
                and (lambda got: got[:4] == ["--model", "fable-id", "--effort", "high"] and got[4].strip())(launched(e, "orders")), told)
        told = e.said("can you get opus to look into why the supplier import got so slow")
        s.check("however he puts it: \"can you get opus to look into …\" (model)", launching(told) == ("catalog", "opus-id", None) and launched(e, "catalog")[:2] == ["--model", "opus-id"], told)
        told = e.said("have fable on medium compare our two carriers on cost per parcel")
        s.check("and \"have fable on medium compare …\" (model)", launching(told) == ("logistics", "fable-id", "medium"), told)
        before = {p: os.path.getmtime(os.path.join(e.folder(p), "launched.txt")) for p in ("orders", "catalog", "logistics")}
        told = e.said("spin up a new agent on gemini to tidy the payout schedule docs")
        why = ((told.get("effect") or {}).get("why") or {})
        s.check("a model the launcher does not offer is refused, said as that model, and nothing is started on another (model)",
                effect(told) == "not_launched" and why.get("kind") == "not_offered" and why.get("setting") == "model"
                and not os.path.exists(os.path.join(e.folder("payouts"), "launched.txt")) and before == {p: os.path.getmtime(os.path.join(e.folder(p), "launched.txt")) for p in before}, told)
        s.check("a remark that opens with a model is not taken for one", launching(e.said("with opus it is too slow")) is None)


LOOKED = """I looked into why refunds for double-charged customers sometimes fail.

## What I found
- 212 refunds were attempted in the last 30 days and 19 failed (9%).
- 17 of the 19 failures are the same cause: the refund is sent to the payment provider with the id of the duplicate charge's *authorisation*, not its *capture*. That works when the two ids happen to match (single-capture orders) and fails with `charge_not_refundable` when the order was captured in two parts (split shipments).
- The other 2 failures were cards that had expired; the provider rejects those and there is nothing to fix on our side, but we never told the customer.
- Nothing retries a failed refund, and the order page still shows "refunded", so support only hears about it when the customer complains. Median time to notice: 6 days.

## What it would take
1. Use the capture id when refunding (`orders/refunds.ts`, about 15 lines, plus a test with a split shipment). Half a day.
2. Re-run the 17 stuck refunds once that ships: a one-off script, 1 hour. Total owed to customers: $1,284.
3. Show "refund failed" on the order page and email the customer when a card has expired: 1 day.

I have changed nothing. I would do 1 and 2 now and leave 3 for you to decide on, since it changes what customers see."""

LETTER = """Here is the email I would send to the 14 customers. Nothing has gone out yet.

Subject: We charged you twice, and we've refunded it

Hi {first_name},

On Tuesday a fault on our side charged your card twice for order {order_number}. That was our mistake. We refunded the second charge of {amount} today; it should reach your account in 3 to 5 business days.

You don't need to do anything. If the refund hasn't arrived by next Friday, reply to this email and we'll chase it with your bank.

Sorry for the trouble,
The Parts Team

Send it as written, or do you want changes?"""


def reading(e):
    s = e.s
    with s.section("A long report, and something to read whole"):
        e.report("looker", "orders", "orders refund failures", "said", LOOKED)
        brief = e.by("looker")
        n = len(brief["text"].split()) if brief else 0
        # how long the summary is, and its kind, are checked; which numbers it kept is the model's to choose
        s.check("what it finds comes back as an executive summary, longer than a headline and far shorter than the report (model)", brief and brief.get("kind") in ("report", "needs-you") and 28 <= n <= 100, brief and brief["text"])
        print("        it said: " + (brief["text"] if brief else "nothing"))
        e.report("refunds", "orders", "orders refunds", "said", LETTER)
        letter = e.by("refunds")
        s.check("a message that holds something to read whole is offered by name (model)", letter and letter.get("read") and letter.get("long"), letter and (letter.get("read"), letter["text"]))
        s.check("and a short report offers nothing to read (model)", not (e.by("import") or {}).get("read"))
