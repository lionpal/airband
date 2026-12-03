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

Each message is a line of `{"heard": <what it was given>}` in <got>, written as it arrives (a delivery command's
also has `"said"`, its answer). Its answer is "Done: " and the line he said (`answer`), or "Stopped part way."
when a stop ended its turn: a suite finds it in the chat by comparing it whole with `answer` of what it sent.
"""
import json, subprocess, sys, threading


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
    subprocess.Popen([bin, "report", "--id", ident, "--harness", "script", "--cwd", cwd, "said", said], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)


def given(got):
    """What a stand-in was given, in order: [{"heard", "said"}]."""
    try:
        with open(got) as f:
            return [json.loads(line) for line in f if line.strip()]
    except FileNotFoundError:
        return []


if __name__ == "__main__":
    {"held": held, "deliver": deliver}[sys.argv[1]](*sys.argv[2:6])
