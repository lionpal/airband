#!/usr/bin/env python3
"""End to end, for notifications: a real tower, a throwaway home, and a stand-in for the relay.

    tools/e2e-push.py        about two minutes, no model

The stand-in relay takes what the tower asks it to hand to a push service and keeps it. Each notification is
then opened here, with the pairing's secret and nothing from the tower's code (`wire.Pairing`: HKDF-SHA256 by hand
and ChaCha20-Poly1305 from Python's `cryptography`, with the labels core states), which shows the sealing is the
published one and that the relay's part of the request holds nothing readable. Checked: what is sent and to whom,
that it is sent once, that a phone showing the chat is left alone and one only following it is not, a permission
card (also with the app closed a while), that nothing is ever sent to take a notification down (they stay in his
history), that a count of those waiting goes quiet and under no tag, and an address the push service says has
gone. With no model, a message
is a question if the agent said so and a report otherwise; that chatter gets no notification is checked in the
tower's own tests. What the tower asked of the relay, and what came of it, is read from its `/v1/status`.
"""
import base64, json, os, threading
from http.server import BaseHTTPRequestHandler

import wire
from harness import Radio, Suite, steady, until

pairing = wire.Pairing()
ADDRESS = os.urandom(32).hex()
pushes, answer_with = [], [200]


class Relay(BaseHTTPRequestHandler):
    """The relay, as far as the tower's pull and push go: a pull is held a moment and nothing ever comes; a push
    is kept, and answered as `answer_with` says (200 sent, 410 gone)."""
    protocol_version = "HTTP/1.1"
    def log_message(self, *_): pass
    def reply(self, code, body=b""):
        self.send_response(code)
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def do_PUT(self): self.reply(204)
    def do_GET(self):
        # a pull is held open a while, as the relay holds it; nothing ever comes
        threading.Event().wait(3)
        self.reply(204)
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("content-length", 0)))
        if self.path != wire.relay_path("push", pairing.channel):
            return self.reply(404)
        pushes.append({"auth": self.headers.get("authorization"), "raw": body, **json.loads(body)})
        code = answer_with[0]
        self.reply(code, json.dumps({"sent": True} if code == 200 else {"sent": False, "why": "gone"}).encode())


def opened(sealed):
    """What a notification does, opened with the pairing's secret: shows a line, or says how many wait on him."""
    return json.loads(pairing.open("push", base64.b64decode(sealed)))


def shown(p):
    """The line a notification shows, as the phone opens it; None for a count."""
    o = opened(p["sealed"])
    return o["notice"] if o["act"] == "show" else None


def shows():
    """The notifications asked for that show a line, in order."""
    return [p for p in list(pushes) if shown(p)]


def bare(text, p):
    """What the relay can read, less the address and the tag: random hex, which can spell "e2e" by chance."""
    for v in (p["to"], p.get("replaces") or ""):
        text = text.replace(v.encode(), b"")
    return text


def downs():
    """Any asked for that would take a line down: never one."""
    return [(o, p) for p in list(pushes) for o in [opened(p["sealed"])] if o["act"] == "withdraw"]


def counts():
    """The ones asked for that carry only how many wait on him, opened, each with what the relay was asked."""
    return [(o, p) for p in list(pushes) for o in [opened(p["sealed"])] if o["act"] == "count"]


def pushed(count, within=20):
    """Wait until that many notifications showing a line have been asked for in all."""
    return until(lambda: len(shows()) >= count, within)


def quiet(count, for_seconds=8):
    """Nothing more is shown in the time a notification takes to be decided and sent: nothing says it was
    decided against, so this is watched for that long."""
    return steady(lambda: len(shows()) == count, for_seconds)


with Suite("push") as s:
    project = s.folder("code", "shop")
    relay = s.serve(Relay)
    tower = s.tower(permission_wait=30, relay=f"http://127.0.0.1:{relay.server_address[1]}", pairings=[{"name": "phone", "secret": pairing.secret}])
    # the paired phone speaks sealed, straight to the tower; another radio with the tower's radio token
    phone = None

    def http(method, path, body=None, radio="phone", showing=True, timeout=40):
        if radio == "phone":
            return phone.http(method, path, body, showing=showing, timeout=timeout)
        return tower.http(method, path, body, radio=radio, showing=showing, timeout=timeout)
    def report(*words, agent="a1"):
        return tower.report(agent, project, *words, timeout=60)
    def feed(showing=False):
        return http("GET", wire.path("Feed") + "?since=0", showing=showing)[1] or {"messages": []}
    def allow(note, showing=True):
        """Allow, sent as the answer to the message a notification named: the reply once it is answered."""
        body = {"text": "Allow", "id": os.urandom(6).hex(), "re": note["id"], "act": {"kind": "verdict", "allow": True}}
        took = until(lambda: (lambda t: t if (t or {}).get("state") == "answered" else None)(http("POST", wire.path("Utterance"), body, showing=showing)[1]), 30)
        return (took or {}).get("reply") or {}
    def asked_of_relay():
        """What the tower says it asked the relay to show, and what came of each, as its page has it."""
        return [p for p in (tower.status() or {}).get("pushes", []) if p.get("line")]
    out = []
    def ask_permission():
        out.append(report("permission", "run `npm run deploy`").returncode)

    tower.start()
    phone = Radio(pairing, tower.base)

    with s.section("No phone can be woken yet"):
        report("asked", "Ship the first fix?")
        until(lambda: [m for m in feed()["messages"] if m["text"] == "Ship the first fix?"])
        s.check("with no address given, nothing is asked of the relay", quiet(0, 7) and not asked_of_relay())

    with s.section("The phone says where it can be woken, and is not looking"):
        s.check("the tower takes the address", http("POST", wire.path("Push"), {"provider": "apns", "token": ADDRESS})[0] == 200)
        http("POST", wire.path("Push"), {"provider": "apns", "token": ADDRESS})
        s.check("and the phone can be woken, as its page says", until(lambda: (tower.paired(pairing.channel) or {}).get("wakeable")), tower.paired(pairing.channel))
        report("asked", "Rewrite the two easy questions, or leave them?")
        s.must("a question wakes it", pushed(1))
        p = shows()[0]
        note = shown(p)
        s.check("the relay is asked as this channel's tower, for that address, and told only that it is a question, under the line's tag",
                p["auth"] == f"Bearer {pairing.pull_token}" and p["to"] == ADDRESS and p["provider"] == "apns" and p["question"] is True and p["replaces"] == pairing.notice_tag(note["id"]) and sorted(k for k in p if k not in ("auth", "raw")) == ["provider", "question", "replaces", "sealed", "to"], {k: v for k, v in p.items() if k != "raw"})
        s.check("the tag says nothing of the line", note["id"].encode() not in p["raw"])
        plain = json.dumps({k: v for k, v in p.items() if k not in ("auth", "raw", "sealed")}).encode()
        # a leak check: none of what the suite gave the tower is anywhere the relay can read it
        s.check("nothing the relay is given can be read: no name, no words", not [w for w in (b"shop", b"Rewrite", b"e2e") if w in bare(plain, p) or w in bare(p["raw"].replace(p["sealed"].encode(), b""), p)],
                [w for w in (b"shop", b"Rewrite", b"e2e") if w in p["raw"]])
        s.check("opened with the pairing's secret, it says who asked and what", note["from"] == "shop 1" and note["badge"] == "S1" and note["agent"] and note["group"] == "shop" and note["station"] == "e2e" and note["kind"] == "needs-you" and note["text"] == "Rewrite the two easy questions, or leave them?", note)
        line = [m for m in feed()["messages"] if m["text"] == "Rewrite the two easy questions, or leave them?"]
        s.check("and names the message an answer goes to", line and note["id"] == line[-1]["id"], note)
        s.check("once: the same message is not sent again, though the phone follows the chat without showing it", quiet(1))

    with s.section("A report"):
        first = shown(shows()[0])["id"]
        report("said", "The checker passes on all twelve units.")
        s.check("something no model read wakes it too, as what it is, and is not called a question", pushed(2) and shows()[1]["question"] is False and shown(shows()[1])["kind"] == "unjudged")
        # the question before it is no longer news: its agent said something newer. Its notification stays in his
        # history: nothing is sent under its tag, and nothing to take anything down
        s.check("the question it took the place of keeps its notification: nothing more goes under its tag",
                steady(lambda: not downs() and not [p for p in list(pushes) if p.get("replaces") == pairing.notice_tag(first) and shown(p) is None], 8), downs())

    with s.section("The phone has the chat open"):
        showing, looking, saw_card = threading.Event(), threading.Event(), threading.Event()
        def show_chat():
            rev = 0
            while not showing.is_set():
                got = http("GET", wire.path("Feed") + f"?since={rev}&wait=2")[1]
                rev = got["rev"] if got else rev
                # the tower has answered one: it knows the chat is in front of him
                looking.set()
                # the card came to the chat he is looking at, and asking for what follows it tells the tower he has it
                if any(m.get("permission") and m["open"] for m in (got or {"messages": []})["messages"]) and http("GET", wire.path("Feed") + f"?since={rev}")[0] == 200:
                    saw_card.set()
        reader = threading.Thread(target=show_chat); reader.start()
        s.on_end(showing.set)
        s.must("the phone is following the chat", looking.wait(10))
        report("asked", "Deploy to staging now?")
        s.check("what arrives while he is looking at the chat wakes nothing", quiet(2))
        asking = threading.Thread(target=ask_permission); asking.start()
        # the card is in the chat he is looking at, and the tower has been told he has it
        s.check("the card reaches the chat he is looking at", saw_card.wait(10))
        showing.set(); reader.join()

    with s.section("He puts the phone down with a permission card waiting"):
        # the card was put while the chat was open and he has not seen it change since: a second card, now
        s.check("the card he saw arrive wakes nothing", quiet(2, 6))
        card = [m for m in feed()["messages"] if m.get("permission") and m["open"]]
        if card:
            http("POST", wire.path("Utterance"), {"text": "Deny", "id": os.urandom(6).hex(), "re": card[-1]["id"], "act": {"kind": "verdict", "allow": False}})
        asking.join(40)
        asking = threading.Thread(target=ask_permission); asking.start()
        s.must("a permission card wakes the phone that was there a moment ago", pushed(3))
        note = shown(shows()[2])
        s.check("it says it is a permission card, and is put as a question", note.get("permission") is True and shows()[2]["question"] is True, note)
        s.check("it says what will run, word for word", (tower.leave(note["id"]) or {}).get("what") == "run `npm run deploy`", (note, tower.leave(note["id"])))
        reply = allow(note)
        asking.join(40)
        s.check("Allow, sent as the answer to the message the notification named, lets it run", reply.get("effect") == {"effect": "leave", "allow": True} and out[-1:] == [0], (reply, out))

    with s.section("Another radio looking does not stand in for the phone"):
        http("GET", wire.path("Feed") + "?since=999999", radio="desk")
        report("asked", "Merge it?", agent="a2")
        s.check("the phone is still woken", pushed(4))

    with s.section("The push service says the address has gone"):
        answer_with[0] = 410
        report("asked", "Tag the release?")
        s.check("the tower asks, and is told", pushed(5))
        s.check("and forgets the address: the phone can no longer be woken", until(lambda: (tower.paired(pairing.channel) or {}).get("wakeable") is False, 10), tower.paired(pairing.channel))
        answer_with[0] = 200
        report("asked", "Publish the notes?")
        s.check("nothing more is asked for it", quiet(5))
        came = [p["came"] for p in asked_of_relay()]
        s.check("the tower's page says what was asked of the relay, for which radio, and what came of each",
                came == [{"came": "sent"}] * 4 + [{"came": "gone"}] and all(p["radio"] == pairing.channel for p in asked_of_relay()), asked_of_relay())
        # leak checks: the log, which he may send, names the radio by id only and holds no secret
        log = open(tower.logfile).read()
        s.check("the log names the radio by id only", '"phone"' not in log, [l for l in log.splitlines() if "phone" in l])
        s.check("and holds no address", ADDRESS not in log and pairing.secret not in log)

    with s.section("The app has been closed a while, and an agent asks leave"):
        http("POST", wire.path("Push"), {"provider": "apns", "token": ADDRESS})
        # No radio heard from for longer than the tower counts one as there (`THERE`, a minute): the phone is in his
        # pocket. No radio may speak meanwhile; the tower's page says when it no longer counts one as there.
        s.must("after a while with no radio heard from, the tower counts none as there", until(lambda: (tower.status() or {}).get("following") is False, 90, 1))
        before, out[:] = len(shows()), []
        asking = threading.Thread(target=ask_permission); asking.start()
        s.must("the request is still put to him, and the phone is woken for it", pushed(before + 1))
        note = shown(shows()[before])
        s.check("as a permission card, for the lock screen's Allow and Deny", note.get("permission") is True and not note.get("cut"), note)
        s.check("with the command", (tower.leave(note["id"]) or {}).get("what") == "run `npm run deploy`", (note, tower.leave(note["id"])))
        reply = allow(note, showing=False)
        asking.join(40)
        s.check("Allow from the notification lets it run", reply.get("effect") == {"effect": "leave", "allow": True} and out[-1:] == [0], (reply, out))
        # answered: its notification stays; at most the badge's new count comes, quiet, about no line
        s.check("nothing takes the card's notification down, and only counts go quiet, under no tag and never as a question",
                steady(lambda: not downs() and all(p["quiet"] is True and not p.get("replaces") and p["question"] is False and not p.get("passive") for _, p in counts()) and all(not p.get("quiet") for p in shows()), 3), (downs(), counts()))
