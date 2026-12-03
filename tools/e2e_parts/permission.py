"""Requests for leave and questions an agent's tool puts to him; names and identity; who may use which door."""
import threading

import wire
from e2e_parts.fixture import effect, sent_to
from harness import until


def permission(e):
    s = e.s
    with s.section("Permission"):
        def ask(what, out):
            r = e.report("deploy", "orders", "orders deploy", "permission", what, harness_id="script", deliver=False)
            out.append((r.returncode, r.stdout.strip()))

        def asking(what):
            out, seen = [], e.cards()
            t = threading.Thread(target=ask, args=(what, out))
            t.start()
            return t, out, e.card("deploy", after=seen)
        t, out, card = asking("run `npm run deploy`")
        s.must("the request reaches him as a card", card)
        leave = e.tower.leave(card["id"]) or {}
        s.check("the request is put to him word for word, as a yes or no", leave.get("what") == "run `npm run deploy`" and leave.get("agent") == "deploy" and "ended" not in leave
                and card["options"] == ["Allow", "Deny"] and card.get("permission"), (card, leave))
        s.check("handing the decision back is refused", effect(e.said("Do whatever you think is best.", re=card["id"])) == "needs_yes_or_no")
        told = e.said("Allow", re=card["id"], act={"kind": "verdict", "allow": True})
        t.join(30)
        s.check("Allow goes back to the harness as yes", told.get("effect") == {"effect": "leave", "allow": True} and out == [(0, "")] and (e.tower.leave(card["id"]) or {}).get("ended") == "allowed", (told, out))
        before = len(e.feed()["messages"])
        told = e.said("Allow", re=card["id"], act={"kind": "verdict", "allow": True})
        s.check("a second tap on a request that is over allows nothing and reaches nobody", told.get("request_over") is True and not told.get("effect") and len(e.feed()["messages"]) == before, told)
        t, out, card = asking("run `./migrate --env production`")
        s.must("the second request reaches him as a card", card)
        told = e.said("run it on staging first", re=card["id"])
        t.join(30)
        s.check("his own words refuse it and are passed on as the reason", told.get("effect") == {"effect": "leave", "allow": False} and out == [(1, "run it on staging first")] and (e.tower.leave(card["id"]) or {}).get("ended") == "refused", (told, out))
        # a harness's own tool for asking him something comes through the same door, and is put to him as the question it is
        seen = e.cards()
        _, asked = e.own("POST", wire.agent_path("Permission"), {"schema": wire.AGENT_SCHEMA, "agent": {"id": "deploy", "harness": "claude-code", "cwd": e.folder("orders"), "title": "orders deploy"},
                                                         "what": "use AskUserQuestion", "detail": "AskUserQuestion\n{…}", "question": {"text": "Which disk should I clear to make room?", "choices": ["The NAS", "The internal disk"]}})
        card = e.card("deploy", after=seen, permission=False)
        s.check("a question an agent asks through its harness is shown as that question, with its own answers", card and card["text"] == "Which disk should I clear to make room?" and card["options"] == ["The NAS", "The internal disk"], card)
        if card and asked:
            told = e.said("The NAS", re=card["id"])
            answer = e.own("GET", f"{wire.agent_path('PermissionAnswer', id=asked['id'])}?wait=5")[1] or {}
            s.check("and his answer goes back to it as the answer", effect(told) == "answered" and answer.get("message") == "The NAS", (told, answer))
        t, out, card = asking("run `rm -rf build`")
        s.must("the third request reaches him as a card", card)
        plain = e.said("yes")
        still = e.card("deploy", after=set(), seconds=2)
        s.check("a \"yes\" that is not said to the request does not answer it", (plain.get("effect") or {}).get("effect") != "leave" and still and still["id"] == card["id"] and out == [], (plain, out))
        told = e.said("yeah, that's fine", re=card["id"])
        t.join(30)
        s.check("said in reply to it, a plain yes in his own words allows it (model)", told.get("effect") == {"effect": "leave", "allow": True} and out == [(0, "")], (told, out))
        t, out, card = asking("run `sleep 1`")
        s.must("the fourth request reaches him as a card", card)
        t.join(60)
        s.check("no answer is not a yes: the harness is told to ask some other way (exit 2)", out == [(2, "")], out)
        left = e.message(card["id"])
        s.check("and the card stops offering an answer, and says it is asked at the keyboard now", left and not left.get("options") and not left.get("permission") and (e.tower.leave(card["id"]) or {}).get("ended") == "at-keyboard", (left, e.tower.leave(card["id"])))


def names(e):
    s = e.s
    with s.section("Names and identity"):
        seen = e.feed()
        e.report("payouts", "payouts", "payouts friday email", "checkin")
        changed = e.feed(seen["rev"])
        whole = e.feed()
        now = e.agent("payouts", whole).get("parts", {}).get("number")
        # the roster carries the new name: its earlier messages are not sent again, and are shown under it
        s.check("a renamed session's new name comes in the roster, and its earlier messages are not sent again", now == "friday email" and changed["roster_rev"] != seen["roster_rev"] and not any(m.get("agent") == "payouts" for m in changed["messages"]), [(m.get("agent"), m["from"]) for m in changed["messages"]])
        s.check("its earlier messages are shown under the new name", any(m.get("agent") == "payouts" and m["from"] == now for m in whole["messages"]), [(m.get("agent"), m["from"]) for m in whole["messages"] if m.get("agent") == "payouts"])
        e.report("ask2", "orders", "orders two", "asked", "Ship the fix?")
        opened = until(lambda: e.by("ask2"), 10)
        s.must("its question is in the chat", opened)
        e.report("ask2", "orders", "orders two", "signoff")
        e.report("ask3", "orders", "orders two", "checkin")
        s.check("a question from an agent that has gone does not pass to whoever takes its name", opened["id"] not in e.feed()["open"])


def access(e):
    s = e.s
    with s.section("Access"):
        s.check("a radio's token cannot report as an agent", e.http("POST", wire.agent_path("Events"), {"schema": wire.AGENT_SCHEMA})[0] == 401)
        s.check("and cannot read the status page", e.http("GET", wire.STATUS)[0] == 401)
