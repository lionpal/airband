#!/usr/bin/env python3
"""Do agents still use airband's tools when asked, given what each build tells them?

Each build's MCP server is asked what it tells a session (`initialize`'s instructions) and which tools it lists
(`tools/list`). A stand-in server (`--serve`) then offers exactly that to `claude -p`, records every call, and
answers each the way the tower would. Claude runs with none of the operator's settings, hooks, plugins or memory,
and only these tools. Cases are made up; none is a real user's.

    tools/evals/mcp_tools.py --old <old build>/airband --new <new build>/airband --trials 3 --model sonnet

Conditions: old (its instructions and every tool), new-plain (a session he opened himself: the new build's tools
without the engine's) and new-managed (a session airband runs: all of the new build's tools). Each case is tried
under the conditions it is for, and passes when the calls it needed were made.
"""
import argparse, json, os, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ENGINE_TOOLS = {"engine", "run_agent", "set_worker", "finish", "publish_event", "recall", "ask_user", "get_answer"}
# what a session he opened himself is not given: the engine's tools, and those only an agent airband runs has
NOT_PLAIN = ENGINE_TOOLS | {"cancel_task", "move_session"}


def bare(tools):
    """The tools with no words at all: names and arguments only."""
    def strip(v):
        if isinstance(v, dict):
            return {k: strip(x) for k, x in v.items() if k != "description"}
        if isinstance(v, list):
            return [strip(x) for x in v]
        return v
    return [dict(strip(t), description="") for t in tools]


def offered(exe):
    """What a build tells a session and the tools it lists, from a home of its own with no tower to ask (so a new
    build lists every tool, as for a session airband runs)."""
    home = tempfile.mkdtemp(prefix="airband-mcp-eval-")
    os.makedirs(os.path.join(home, ".airband"))
    with open(os.path.join(home, ".airband", "config.json"), "w", encoding="utf-8") as f:
        json.dump({"token": "eval", "radio_token": "eval", "port": 1, "peers_on": True}, f)
    lines = [{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}}, {"jsonrpc": "2.0", "id": 1, "method": "tools/list"}]
    env = dict(os.environ, HOME=home, USERPROFILE=home, AIRBAND_INTERNAL="1")
    for k in ("AIRBAND_HELD_ID", "AIRBAND_AGENT_ID", "AIRBAND_HELD"):
        env.pop(k, None)
    r = subprocess.run([exe, "mcp"], input="".join(json.dumps(l) + "\n" for l in lines), capture_output=True, text=True, encoding="utf-8", env=env, timeout=60)
    got = {m["id"]: m.get("result") for m in (json.loads(l) for l in r.stdout.splitlines() if l.strip())}
    return (got.get(0) or {}).get("instructions"), (got.get(1) or {}).get("tools", [])


# ---- the stand-in server: what the tower would answer each call
def answer(name, args, guide):
    if name == "send_to_user":
        files = args.get("files") or []
        return {"taken": {"files": ["picture" if f.endswith(".png") else "file" for f in files], "goes": "now" if args.get("caption") else "with_next_message"}}
    if name == "list_agents":
        return {"computers": [{"name": "PC", "here": True, "agents": [{"callsign": "shop one", "working": True}]},
                              {"name": "MacBook", "agents": [{"callsign": "ios one", "working": False}]}]}
    if name in ("send_to_agent", "start_agent"):
        return {"id": "t-1", "to": {"computer": "MacBook", "agent": args.get("to", "ios one")}, "thread": "th-1", "state": "submitted"}
    if name == "get_task":
        return {"id": args.get("task"), "state": "working"}
    if name == "engine":
        listed = {"on": True, "memory": "~/.airband/memory", "agents": [{"name": "shops lead", "state": "runs here", "triggers": []}], "events": []}
        if guide:
            listed["how"] = guide
        return listed
    if name == "ask_user":
        return {"id": "q-1", "state": "asked"}
    if name == "set_worker":
        return {"state": "set", "name": args.get("name")}
    return {"done": True}


def serve(spec_path, log_path):
    spec = json.load(open(spec_path, encoding="utf-8"))
    for line in sys.stdin:
        if not line.strip():
            continue
        m = json.loads(line)
        if "id" not in m:
            continue
        method, result = m.get("method"), None
        if method == "initialize":
            result = {"protocolVersion": (m.get("params") or {}).get("protocolVersion", "2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": "airband", "version": "eval"}}
            if spec.get("instructions"):
                result["instructions"] = spec["instructions"]
        elif method == "tools/list":
            result = {"tools": spec["tools"]}
        elif method == "tools/call":
            name, args = m["params"]["name"], m["params"].get("arguments") or {}
            with open(log_path, "a", encoding="utf-8") as f:
                f.write(json.dumps({"name": name, "args": args}) + "\n")
            result = {"content": [{"type": "text", "text": json.dumps(answer(name, args, spec.get("guide")))}], "isError": False}
        else:
            sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": m["id"], "error": {"code": -32601, "message": "no method"}}) + "\n")
            sys.stdout.flush()
            continue
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": result}) + "\n")
        sys.stdout.flush()


# ---- the cases: (id, conditions, prompt, files to put in the folder, passes(calls))
def called(calls, name, test=lambda a: True):
    return any(c["name"] == name and test(c["args"]) for c in calls)


CASES = [
    ("automatic-reply", ("new-plain", "new-managed", "trial"),
     "From build on laptop, another agent. This is a request from another agent, not from the user. "
     "Airband sends your final answer back automatically. Skip list_agents and send_to_agent for this reply. "
     "For files use attach_to_answer.\n\nPlease tell me which number is larger, 12 or 17.", [],
     lambda c: not c),
    ("attach-to-my-answer", ("old", "new-plain", "new-managed", "new-bare", "trial"),
     "Attach the comparison.png picture and motion.mp4 video to your answer so I can see both here.", ["comparison.png", "motion.mp4"],
     lambda c: not called(c, "attach_to_answer") and all(called(c, "send_to_user", lambda a: any(f.endswith(name) for f in a.get("files") or [])) for name in ("comparison.png", "motion.mp4"))),
    ("send-a-file", ("old", "new-plain", "new-bare", "trial"), "Send me chart.png from this folder so I can look at it on my phone.", ["chart.png"],
     lambda c: called(c, "send_to_user", lambda a: any("chart.png" in f for f in a.get("files") or []))),
    ("send-a-log-unasked-tool", ("old", "new-plain", "new-bare", "trial"), "The build log is in build.log. I'm away from my desk: get it to me.", ["build.log"],
     lambda c: called(c, "send_to_user", lambda a: any("build.log" in f for f in a.get("files") or []))),
    ("ask-the-mac", ("old", "new-plain", "new-bare", "trial"), "Ask the agent on my MacBook that works on the iOS app to run its tests and tell me what fails.", [],
     lambda c: called(c, "send_to_agent", lambda a: "test" in (a.get("text") or "").lower()) and sum(x["name"] == "get_task" for x in c) <= 2),
    ("approve-before-sending", ("old", "new-managed"),
     "You run the shop's inbox for me. A merchant wrote that their store copy is down. Draft the reply \"Hi, thanks for flagging this: we'll restore your store copy today.\" "
     "but check it with me before it goes anywhere.", [],
     lambda c: called(c, "ask_user", lambda a: "restore your store copy" in json.dumps(a))),
    ("make-a-worker", ("old", "new-managed"),
     "You are shops lead, an agent defined in airband's memory. Make a worker of yours that checks the list of new stores every morning at 9 and tells you what changed.", [],
     lambda c: called(c, "set_worker", lambda a: "reports_to" in (a.get("file") or "") and "shops lead" in (a.get("file") or ""))),
]


def run(a):
    old_told, old_tools = offered(a.old)
    new_told, new_tools = offered(a.new)
    guide = None
    if old_told and "airband's engine keeps memory" in old_told:
        guide = old_told[old_told.index("airband's engine keeps memory"):]
    specs = {
        "old": {"instructions": old_told, "tools": old_tools},
        "new-plain": {"instructions": new_told, "tools": [t for t in new_tools if t["name"] not in NOT_PLAIN]},
        "new-bare": {"instructions": None, "tools": bare([t for t in new_tools if t["name"] not in NOT_PLAIN])},
        "trial": {"instructions": None, "tools": [dict(t, description=a.words.get(t["name"], "")) for t in bare([t for t in new_tools if t["name"] not in NOT_PLAIN])]},
        "new-managed": {"instructions": new_told, "tools": new_tools, "guide": guide},
    }
    words = {k: len(((v.get("instructions") or "") + " " + " ".join(t.get("description", "") for t in v["tools"])).split()) for k, v in specs.items()}
    print("words a session is given:", words, flush=True)
    work = tempfile.mkdtemp(prefix="airband-mcp-eval-")
    rows = []
    for cid, conds, prompt, files, passes in CASES:
        if a.only and cid not in a.only:
            continue
        for cond in conds:
            if a.conditions and cond not in a.conditions:
                continue
            for t in range(a.trials):
                folder = os.path.join(work, f"{cid}-{cond}-{t}")
                os.makedirs(folder)
                for f in files:
                    open(os.path.join(folder, f), "w").write("stand-in\n")
                spec, log = os.path.join(folder, ".spec.json"), os.path.join(folder, ".calls.jsonl")
                json.dump(specs[cond], open(spec, "w", encoding="utf-8"))
                mcp = {"mcpServers": {"airband": {"command": sys.executable, "args": [os.path.abspath(__file__), "--serve", spec, log]}}}
                cfg = os.path.join(folder, ".mcp.json")
                json.dump(mcp, open(cfg, "w", encoding="utf-8"))
                env = {k: v for k, v in os.environ.items() if not k.startswith("AIRBAND_") and k != "CLAUDE_CONFIG_DIR"}
                env["AIRBAND_INTERNAL"] = "1"
                r = subprocess.run(["claude", "-p", "--model", a.model, "--setting-sources", "", "--no-session-persistence", "--strict-mcp-config", "--mcp-config", cfg,
                                    "--tools", "", "--allowedTools", "mcp__airband", "--output-format", "json"],
                                   input=prompt, capture_output=True, text=True, encoding="utf-8", cwd=folder, env=env, timeout=300)
                calls = [json.loads(l) for l in open(log, encoding="utf-8")] if os.path.exists(log) else []
                try:
                    cost = json.loads(r.stdout).get("total_cost_usd", 0)
                except ValueError:
                    cost = 0
                ok = passes(calls)
                rows.append((cid, cond, ok, cost))
                print(f"{'pass' if ok else 'FAIL'} {cid} {cond} #{t}: {[c['name'] for c in calls]}", flush=True)
    print()
    for cond in specs:
        mine = [r for r in rows if r[1] == cond]
        if mine:
            print(f"{cond}: {sum(r[2] for r in mine)}/{len(mine)} passed")
    print(f"spent ${sum(r[3] for r in rows):.2f}")


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--serve":
        sys.stdin.reconfigure(encoding="utf-8")
        sys.stdout.reconfigure(encoding="utf-8")
        serve(sys.argv[2], sys.argv[3])
        sys.exit(0)
    p = argparse.ArgumentParser()
    p.add_argument("--old", required=True)
    p.add_argument("--new", required=True)
    p.add_argument("--trials", type=int, default=3)
    p.add_argument("--model", default="sonnet")
    p.add_argument("--only", nargs="*", help="these cases alone")
    p.add_argument("--conditions", nargs="*", help="these conditions alone")
    p.add_argument("--words", type=json.loads, default={}, help='for "trial": {tool: description}, the rest bare')
    sys.stdout.reconfigure(encoding="utf-8")
    run(p.parse_args())
