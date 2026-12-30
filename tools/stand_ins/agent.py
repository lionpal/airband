"""The stand-in agent the suites use in place of a coding tool: it reports to the tower like any agent
(`airband report`) and keeps every message it is given in a file, one JSON line each, so a suite reads exactly
what arrived.

    agent.py held <airband> <id> <folder> <got>      a program the tower holds: one message a line on standard
                                                    input ({"text": ...} or {"stop": true}) for as long as it runs.
                                                    Asked to "work N", it is busy for N seconds first, and a stop
                                                    ends that turn.
    agent.py deliver <airband> <id> <folder> <got>  a delivery command: one message on standard input, then it ends.
                                                    Its answer is said on its own, after it ends, as the tower
                                                    waits for the command to end before it counts it delivered.
                                                    Asked to "work N", it answers N seconds later.
    agent.py attach <airband> <id> <folder> <got> <file>
                                                    a delivery command that sends <file> back with its answer, as an
                                                    agent does with airband's MCP tool attach_to_answer, then answers
                                                    as `deliver` does. What the tool said is kept as `"attached"`.
    agent.py forward <airband> <id> <folder> <got> <computer>/<agent>
                                                    a delivery command that passes a line he wrote "pass: ..." on to
                                                    an agent on another computer (`airband send`, as the agent it is
                                                    delivered to), then answers as `deliver` does. An answer that
                                                    comes back to it is not passed on. What `airband send` printed
                                                    (`--json`) is kept as `"sent"`.

Each message is a line of `{"heard": <what it was given>}` in <got>, written as it arrives (a delivery command's
also has `"said"`, its answer). Its answer is "Done: " and the line he said (`answer`), or "Stopped part way."
when a stop ended its turn: a suite finds it in the chat by comparing it whole with `answer` of what it sent.
"""
import json, os, subprocess, sys, threading


def answer(text):
    """What it says back: "Done: " and the line that is his (the last of what it was given), cut short."""
    lines = text.strip().splitlines() or [""]
    return "Done: " + lines[-1][:60]


def held(bin, ident, cwd, got):
    report = lambda *words: subprocess.run([bin, "report", "--id", ident, "--harness", "stand-in", "--cwd", cwd, "--held", *words])
    report("checkin")
    stop, more = threading.Event(), threading.Condition()
    turns = []

    def reader():
        for line in sys.stdin:
            try:
                m = json.loads(line)
            except ValueError:
                continue
            if m.get("stop"):
                stop.set()
                continue
            if "text" in m:
                if m.get("receipt"):
                    report("took", m["receipt"])
                with more:
                    turns.append(m["text"])
                    more.notify()
        with more:
            turns.append(None)
            more.notify()

    threading.Thread(target=reader, daemon=True).start()
    while True:
        with more:
            more.wait_for(lambda: turns)
            text = turns.pop(0)
        if text is None:
            break
        with open(got, "a") as f:
            f.write(json.dumps({"heard": text}) + "\n")
        busy = float(text.split("work ")[1].split()[0]) if "work " in text else 0
        report("working")
        # a stop that came after this message was read stops this turn, even if the turn had not begun yet
        stopped = stop.wait(busy) if busy else False
        stop.clear()
        report("said", "Stopped part way." if stopped else answer(text))
    report("signoff")


def deliver(bin, ident, cwd, got):
    words = sys.stdin.read()
    said = answer(words)
    # `line`: what he said, the last line (the first says who it is from, the same each time)
    with open(got, "a") as f:
        f.write(json.dumps({"heard": words, "line": (words.strip().splitlines() or [""])[-1], "said": said}) + "\n")
    # It answers once this command has ended and the tower has seen it end (until then its process id is still
    # there), and asked to "work N", N seconds later: an answer that came first would end the turn before the tower
    # had counted the message delivered.
    busy = words.split("work ")[1].split()[0] if "work " in words else "0"
    subprocess.Popen(["sh", "-c", 'while kill -0 "$1" 2>/dev/null; do sleep 0.05; done; sleep "$2"; shift 2; exec "$@"', "sh", str(os.getpid()), busy, bin, "report", "--id", ident, "--harness", "script", "--cwd", cwd, "said", said], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)


def forward(bin, ident, cwd, got, to):
    words = sys.stdin.read()
    line = (words.strip().splitlines() or [""])[-1]
    sent = None
    # sent while it is being delivered to: the tower knows which agent this is from AIRBAND_AGENT_ID
    if line.startswith("pass: "):
        r = subprocess.run([bin, "send", to, line, "--json"], capture_output=True, text=True, timeout=90)
        try:
            sent = json.loads(r.stdout.strip().splitlines()[-1])
        except (ValueError, IndexError):
            sent = None
    said = answer(words)
    with open(got, "a") as f:
        f.write(json.dumps({"heard": words, "line": line, "said": said, "sent": sent}) + "\n")
    subprocess.Popen([bin, "report", "--id", ident, "--harness", "script", "--cwd", cwd, "said", said], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)


def attach(bin, ident, cwd, got, file):
    words = sys.stdin.read()
    # airband's MCP server, as its coding tool runs it, asked once: the tower knows this agent by AIRBAND_AGENT_ID
    calls = [{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "stand-in", "version": "1"}}},
             {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "attach_to_answer", "arguments": {"files": [file]}}}]
    r = subprocess.run([bin, "mcp"], input="".join(json.dumps(c) + "\n" for c in calls), capture_output=True, text=True, timeout=90, cwd=cwd)
    attached = next((a.get("result") for a in (json.loads(l) for l in r.stdout.splitlines() if l.strip()) if a.get("id") == 1), None)
    said = answer(words)
    with open(got, "a") as f:
        f.write(json.dumps({"heard": words, "line": (words.strip().splitlines() or [""])[-1], "said": said, "attached": attached}) + "\n")
    subprocess.Popen([bin, "report", "--id", ident, "--harness", "script", "--cwd", cwd, "said", said], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)


def given(got):
    """What a stand-in was given, in order: [{"heard", "said"}]."""
    try:
        with open(got) as f:
            return [json.loads(line) for line in f if line.strip()]
    except FileNotFoundError:
        return []


if __name__ == "__main__":
    mode = sys.argv[1]
    {"held": held, "deliver": deliver, "forward": forward, "attach": attach}[mode](*sys.argv[2:7 if mode in ("forward", "attach") else 6])
