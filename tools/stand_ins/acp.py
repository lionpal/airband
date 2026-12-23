"""A stand-in for an agent driven through the Agent Client Protocol: JSON-RPC on its standard input and output,
and nothing reported by itself. It takes a second to open (as a real one takes a moment), notes what it was asked
in the file it is given, one line each, and does what its prompt says: "say X", "nothing", "fail", "ask" (for
leave), "work N".

    acp.py <notes file>
"""
import json, os, sys, threading, time
note = lambda *words: open(sys.argv[1], "a").write(" ".join(words) + "\n")
out = lambda m: (sys.stdout.write(json.dumps(m) + "\n"), sys.stdout.flush())
chunk = lambda sid, text: out({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}}})
cancel, asked = threading.Event(), {}
# what a session can be set to, as a real agent lists it: which efforts there are turns on the model, and a
# session carried on opens as a new one does
EFFORTS = {"stand-in-1": ["low", "mid", "max"], "stand-in-2": ["low", "mid"]}
# its modes: "locked" is listed, and refused when it is asked for, as a real one refuses what it cannot do now
MODES = ["build", "plan", "locked"]
now = {"model": "stand-in-1", "effort": "low", "mode": "build"}
def settings():
    pick = lambda values: [{"value": v, "name": v.replace("stand-in-", "Stand ").capitalize()} for v in values]
    return [{"id": "which", "name": "Model", "category": "model", "type": "select", "currentValue": now["model"], "options": [{"group": "all", "name": "All", "options": pick(EFFORTS)}]},
            {"id": "how-hard", "name": "Effort", "category": "thought_level", "type": "select", "currentValue": now["effort"], "options": pick(EFFORTS[now["model"]])},
            {"id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": now["mode"], "options": [{"value": m, "name": m.capitalize()} for m in MODES]}]
def turn(mid, sid, text):
    if text in ("busy", "began then failed") and not os.path.exists(sys.argv[1] + ".ready"):
        if text == "began then failed":
            out({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {"sessionUpdate": "tool_call", "toolCallId": "step", "title": "Working"}}})
        # -32000 asks for sign-in. A busy executor is an ordinary request error.
        return out({"jsonrpc": "2.0", "id": mid, "error": {"code": -32603, "message": "Failed to send user message: executor has not processed the previous input yet"}})
    if text == "limit after switch":
        for _ in range(300):
            if os.path.exists(sys.argv[1] + ".switched"):
                break
            time.sleep(0.05)
        chunk(sid, "You've hit your usage limit. Try again in 3 hours.")
    elif text.startswith("The previous account reached its usage limit."):
        chunk(sid, "resumed after limit")
    elif text == "busy": chunk(sid, "accepted once ready")
    elif text.startswith("say "): chunk(sid, text[4:])
    elif text == "fail": return out({"jsonrpc": "2.0", "id": mid, "error": {"code": -32603, "message": "the model refused the request"}})
    elif text == "ask":
        asked[900] = (mid, sid)
        return out({"jsonrpc": "2.0", "id": 900, "method": "session/request_permission", "params": {"sessionId": sid, "toolCall": {"toolCallId": "c1", "title": "Deploy the shop", "kind": "execute", "rawInput": {"command": "make deploy"}},
            "options": [{"optionId": "for-ever", "kind": "allow_always", "name": "Always"}, {"optionId": "this-once", "kind": "allow_once", "name": "Yes"}, {"optionId": "not-now", "kind": "reject_once", "name": "No"}]}})
    elif text.startswith("work "):
        if cancel.wait(float(text.split()[1])):
            cancel.clear()
            return out({"jsonrpc": "2.0", "id": mid, "result": {"stopReason": "cancelled"}})
        chunk(sid, "worked")
    out({"jsonrpc": "2.0", "id": mid, "result": {"stopReason": "end_turn"}})
for line in sys.stdin:
    m = json.loads(line)
    method, mid, p = m.get("method"), m.get("id"), m.get("params") or {}
    if method == "initialize":
        time.sleep(1)
        out({"jsonrpc": "2.0", "id": mid, "result": {"protocolVersion": 1, "agentCapabilities": {"loadSession": True}}})
    elif method == "session/new":
        note("new"); out({"jsonrpc": "2.0", "id": mid, "result": {"sessionId": "ses-stand-in", "configOptions": settings()}})
    elif method == "session/load":
        note("load", p["sessionId"]); out({"jsonrpc": "2.0", "id": mid, "result": {"configOptions": settings()}})
    elif method == "session/set_config_option":
        kind = {"which": "model", "how-hard": "effort", "mode": "mode"}.get(p["configId"])
        allowed = {"model": list(EFFORTS), "effort": EFFORTS[now["model"]], "mode": MODES[:2]}.get(kind, [])
        if p["value"] not in allowed:
            out({"jsonrpc": "2.0", "id": mid, "error": {"code": -32602, "message": "Invalid params"}})
        else:
            now[kind] = p["value"]
            if now["effort"] not in EFFORTS[now["model"]]: now["effort"] = "low"
            note("set", kind, p["value"]); out({"jsonrpc": "2.0", "id": mid, "result": {"configOptions": settings()}})
            # and says so to its client, as a real one does after any change
            out({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "ses-stand-in", "update": {"sessionUpdate": "config_option_update", "configOptions": settings()}}})
    elif method == "session/set_mode":
        if p["modeId"] not in MODES[:2]: out({"jsonrpc": "2.0", "id": mid, "error": {"code": -32602, "message": "Invalid params"}})
        else: now["mode"] = p["modeId"]; note("mode", p["modeId"]); out({"jsonrpc": "2.0", "id": mid, "result": {}})
    elif method == "session/prompt":
        note("prompt", p["prompt"][0]["text"])
        threading.Thread(target=turn, args=(mid, p["sessionId"], p["prompt"][0]["text"]), daemon=True).start()
    elif method == "session/cancel": cancel.set()
    elif method is None and mid in asked:
        prompt, sid = asked.pop(mid)
        outcome = m["result"]["outcome"]
        note("answer", outcome.get("optionId") or outcome["outcome"])
        chunk(sid, "answered " + (outcome.get("optionId") or outcome["outcome"]))
        out({"jsonrpc": "2.0", "id": prompt, "result": {"stopReason": "end_turn"}})
note("ended")
