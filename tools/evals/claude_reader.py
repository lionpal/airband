#!/usr/bin/env python3
"""The model that reads for the tower in an eval: `claude -p` on a pinned model, with none of the operator's own
settings, hooks, plugins, memory or tools (`--setting-sources ""`, `--strict-mcp-config`, `--tools ""`), run in an
empty folder. It is the tower's `command` reader: the prompt on standard input, the answer on standard output.
What each call cost is appended to the file named by --cost-log, for the runner's budget.

Claude Code signs in with his own login, read where it is kept; nothing here copies, refreshes or writes it.
"""
import argparse, json, os, subprocess, sys, tempfile

BRIEF = "You rewrite messages. Reply with the JSON asked for and nothing else."


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--model", required=True)
    p.add_argument("--cost-log", required=True)
    p.add_argument("--real-home", required=True)
    a = p.parse_args()
    # UTF-8 both ways, as the tower writes and reads it: on Windows the default is the old code page, which
    # cannot read a closing curly quote
    sys.stdin.reconfigure(encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    prompt = sys.stdin.read()
    env = {k: v for k, v in os.environ.items() if k not in ("CLAUDE_CONFIG_DIR",)}
    # his own home, for his login only; the tower's own calls never report to a tower
    env.update(HOME=a.real_home, USERPROFILE=a.real_home, AIRBAND_INTERNAL="1")
    with tempfile.TemporaryDirectory(prefix="airband-eval-reader-") as cwd:
        r = subprocess.run(["claude", "-p", "--model", a.model, "--setting-sources", "", "--no-session-persistence", "--strict-mcp-config",
                            "--tools", "", "--system-prompt", BRIEF, "--output-format", "json"],
                           input=prompt, capture_output=True, text=True, encoding="utf-8", cwd=cwd, env=env, timeout=180)
    try:
        out = json.loads(r.stdout)
    except json.JSONDecodeError:
        sys.stderr.write(f"claude gave no JSON (exit {r.returncode})\n")
        sys.exit(1)
    with open(a.cost_log, "a") as f:
        f.write(json.dumps({"cost_usd": out.get("total_cost_usd"), "models": sorted(out.get("modelUsage", {}))}) + "\n")
    if out.get("is_error"):
        sys.stderr.write("claude answered with an error\n")
        sys.exit(1)
    sys.stdout.write(out.get("result", ""))


if __name__ == "__main__":
    main()
