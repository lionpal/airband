#!/usr/bin/env python3
"""The end-to-end suites, each once, with what it needs beyond a build with the stand-ins: the one list
scripts/check.sh --full and CI (.github/workflows/ci.yml) both run from.

    tools/suites.py list [--have <need> ...]     the suites this machine can run, one a line (as `<script> <args>`)
    tools/suites.py run [--have <need> ...]      run them side by side, each told apart in what it prints

What a suite can need:
    model        a real model call, through `claude` signed in here (his login, through the guarded paths only)
    claude       Claude Code itself, signed in here
    gemini_key   a Gemini API key in GEMINI_API_KEY, and `agy`
    simulator    an iPhone simulator (Xcode)
    unix         Linux or a Mac (their agents' stand-ins are shell commands); said for itself
    windows      Windows; said for itself
Every suite is run against a build with `--features airband-cli/stand-ins` in CARGO_TARGET_DIR. tools/soak.py is a
measurement (does the tower's memory stay flat over thousands of rounds), run by hand on a Mac, not a suite here.
"""
import os, subprocess, sys, tempfile, time

SUITES = [
    # (name, script and its arguments, what it needs)
    ("relay", ["e2e-relay.py"], ["unix"]),
    ("pull", ["e2e-pull.py"], ["unix"]),
    ("held", ["e2e-held.py"], ["unix"]),
    ("restart-chat", ["e2e-restart-chat.py"], []),
    ("restart", ["e2e-restart.py"], ["unix"]),
    ("guard", ["e2e-guard.py"], ["unix"]),
    ("history", ["e2e-history.py"], ["unix"]),
    ("handoff", ["e2e-handoff.py"], ["unix"]),
    ("links", ["e2e-links.py"], ["unix"]),
    ("scenarios", ["e2e-scenarios.py"], ["unix"]),
    ("push", ["e2e-push.py"], ["unix"]),
    ("peers", ["e2e-peers.py"], ["unix"]),
    ("engine", ["e2e-engine.py"], ["unix"]),
    # builds and runs the radio core's own test against the relay and towers it starts (cargo in PATH)
    ("join", ["e2e-join.py"], []),
    ("e2e", ["e2e.py", "--claude"], ["unix", "model", "claude"]),
    ("commands", ["e2e-commands.py"], ["unix", "claude"]),
    ("phone", ["e2e-phone.py"], ["unix", "simulator"]),
    ("antigravity", ["e2e-antigravity.py"], ["unix", "gemini_key"]),
    ("windows", ["e2e-windows.py"], ["windows"]),
    ("accounts-windows", ["e2e-accounts-windows.py"], ["windows"]),
]
NEEDS = {"model", "claude", "gemini_key", "simulator", "unix", "windows"}
# what the system itself is, never given
SYSTEM = "windows" if os.name == "nt" else "unix"
HERE = os.path.dirname(os.path.abspath(__file__))
# Each suite runs in Python's UTF-8 mode, and what is printed here of its log is UTF-8 too: on Windows the code page
# was the default, and a log with a character outside it stopped a suite, or this, with a UnicodeEncodeError.
UTF8 = {**os.environ, "PYTHONUTF8": "1", "PYTHONIOENCODING": "utf-8:replace"}


def runnable(have):
    unknown = set(have) - (NEEDS - {"unix", "windows"})
    if unknown:
        sys.exit(f"no suite needs {', '.join(sorted(unknown))}: what one can need is {', '.join(sorted(NEEDS))}")
    return [(name, script) for name, script, needs in SUITES if set(needs) <= set(have) | {SYSTEM}]


def run(suites):
    """Side by side: each has a throwaway home, and its own relay, tower and stand-ins on ports of their own."""
    logs = tempfile.mkdtemp(prefix="airband-suites-")
    began = time.monotonic()
    started = []
    for name, script in suites:
        out = open(os.path.join(logs, f"{name}.log"), "w")
        started.append((name, time.monotonic(), out.name, subprocess.Popen([sys.executable, os.path.join(HERE, script[0]), *script[1:]], stdout=out, stderr=subprocess.STDOUT, env=UTF8)))
    failed = False
    for name, start, log, proc in started:
        code = proc.wait()
        result = "ok" if code == 0 else "failed"
        print(f"{name:<12} {result:<6} {int(time.monotonic() - start):>4}s  {log}", flush=True)
        if code:
            failed = True
            with open(log, encoding="utf-8", errors="replace") as f:
                print("".join(f.readlines()[-40:]), flush=True)
    print(f"all suites: {int(time.monotonic() - began)}s")
    return 1 if failed else 0


def main(args):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    what, have = (args[0] if args else "list"), []
    if "--have" in args:
        have = [h for h in args[args.index("--have") + 1:] if not h.startswith("--")]
    suites = runnable(have)
    if what == "list":
        for _, script in suites:
            print(" ".join(script))
        return 0
    if what == "run":
        return run(suites)
    sys.exit(f"tools/suites.py list | run [--have {' '.join(sorted(NEEDS - {'unix', 'windows'}))}]")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
