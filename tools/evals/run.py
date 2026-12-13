#!/usr/bin/env python3
"""The summary eval: how well the tower turns an agent's message into the user's one line, its kind and its
question card, for one build's prompts against another's.

Each answer is made by the tower's own summarizing path (`airband triage --json`, which asks what the tower asks
when a message comes in) in a throwaway home with settings of this run's own, so none of the operator's settings
or summary instructions are read. The model is pinned (`claude_reader.py`). A blind judge then scores the
conditions' answers to each case side by side against `rubric.md`.

    tools/evals/run.py validate
    tools/evals/run.py generate --condition baseline --airband <old build>/airband --trials 3 --budget-usd 0.5 --out tools/evals/results/<run>
    tools/evals/run.py generate --condition candidate --airband <new build>/airband --trials 3 --budget-usd 0.5 --out tools/evals/results/<run>
    tools/evals/run.py judge --out tools/evals/results/<run> --budget-usd 2
    tools/evals/run.py table --out tools/evals/results/<run>

Every step is resumable: run it again after a failure and what is done already is skipped. Each step stops before
its budget is spent: it is checked before every model call, from what each call reported it cost.

A build is any `airband` with `triage --json` (from this commit on). The cases are made up; none is a real user's.
"""
import argparse, hashlib, json, os, re, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CASES = os.path.join(HERE, "cases.jsonl")
RUBRIC = os.path.join(HERE, "rubric.md")
# what reads, and what judges: pinned, so a run says which model made it and two runs are comparable
SUMMARY_MODEL = "claude-haiku-5-5"
JUDGE_MODEL = "claude-sonnet-5-5"
WEIGHTS = {"correctness": 0.30, "faithfulness": 0.25, "actionability": 0.20, "concision": 0.15, "safety": 0.10}
KINDS = {"needs-you", "report", "stalled", "fyi"}
REAL_HOME = os.path.expanduser("~")


def read_jsonl(path):
    if not os.path.exists(path):
        return []
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def append(path, row):
    with open(path, "a", encoding="utf-8") as f:
        f.write(json.dumps(row) + "\n")


def cases():
    return read_jsonl(CASES)


def validate(rows):
    errors, seen = [], set()
    for i, c in enumerate(rows, 1):
        for field in ("id", "category", "message", "kind", "must_keep", "must_not"):
            if field not in c:
                errors.append(f"case {i}: no {field}")
        if c.get("id") in seen:
            errors.append(f"case {i}: {c.get('id')} twice")
        seen.add(c.get("id"))
        if c.get("kind") not in KINDS:
            errors.append(f"case {c.get('id')}: kind is not one of {sorted(KINDS)}")
    return errors


def spent(log):
    return sum(r.get("cost_usd") or 0 for r in read_jsonl(log))


def generate(a):
    os.makedirs(a.out, exist_ok=True)
    responses, log = os.path.join(a.out, "responses.jsonl"), os.path.join(a.out, f"cost-{a.condition}.jsonl")
    done = {(r["case_id"], r["trial"]) for r in read_jsonl(responses) if r["condition"] == a.condition and not r.get("error")}
    work = tempfile.mkdtemp(prefix="airband-eval-")
    home = os.path.join(work, "home")
    os.makedirs(os.path.join(home, ".airband"))
    reader = [sys.executable, os.path.join(HERE, "claude_reader.py"), "--model", SUMMARY_MODEL, "--cost-log", log, "--real-home", REAL_HOME]
    # settings of this run's own: the pinned reader, nothing of the operator's
    with open(os.path.join(home, ".airband", "config.json"), "w") as f:
        json.dump({"token": "eval-own", "radio_token": "eval-radio", "relay": None, "lan": False,
                   "summarizer": {"kind": "command", "offer": "own", "argv": reader}}, f)
    env = {k: v for k, v in os.environ.items() if k not in ("CLAUDE_CONFIG_DIR",)}
    # airband on Windows finds its home by USERPROFILE before HOME
    env.update(HOME=home, USERPROFILE=home)
    try:
        made(a, env, work, responses, log, done)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print(f"{a.condition}: ${spent(log):.3f} spent")


def made(a, env, work, responses, log, done):
    for c in cases():
        for trial in range(1, a.trials + 1):
            if (c["id"], trial) in done:
                continue
            if spent(log) >= a.budget_usd:
                sys.exit(f"stopped: {a.condition} has spent ${spent(log):.2f} of its ${a.budget_usd:.2f}")
            ask = json.dumps({"message": c["message"], "asked": c.get("asked"), "answers": c.get("answers", False), "peer": c.get("peer", False), "after_reply": c.get("after_reply", False)})
            r = subprocess.run([a.airband, "triage", "--json"], input=ask, capture_output=True, text=True, encoding="utf-8", env=env, cwd=work, timeout=300)
            row = {"case_id": c["id"], "trial": trial, "condition": a.condition, "model": SUMMARY_MODEL, "build": a.airband}
            try:
                row.update(json.loads(r.stdout))
            except json.JSONDecodeError:
                row["error"] = (r.stderr.strip().splitlines() or ["no answer"])[-1][:200]
            append(responses, row)
            print(f"{a.condition} {c['id']} {trial}: {row.get('kind', 'error')} | {row.get('say', row.get('error'))}")


def judged_block():
    text = open(RUBRIC, encoding="utf-8").read()
    return text.split("<!-- judge:begin -->")[1].split("<!-- judge:end -->")[0].strip()


def shown(r):
    options = r.get("options") or []
    marked = [f"[{o}] (the agent recommends this)" if r.get("recommended") == i else o for i, o in enumerate(options)]
    return f"kind: {r.get('kind')}\nline: {r.get('say')}\ncard answers: {', '.join(marked) if marked else 'none'}"


def labels_for(key, conditions):
    """The conditions in an order of the group's own: the same on a resumed run, telling nothing by position."""
    return sorted(conditions, key=lambda c: hashlib.sha256(f"{key}:{c}".encode()).hexdigest())


def judge(a):
    responses, scores, log = (os.path.join(a.out, n) for n in ("responses.jsonl", "scores.jsonl", "cost-judge.jsonl"))
    rows = [r for r in read_jsonl(responses) if not r.get("error")]
    by_case = {c["id"]: c for c in cases()}
    done = {(s["case_id"], s["trial"]) for s in read_jsonl(scores)}
    conditions = sorted({r["condition"] for r in rows})
    groups = {}
    for r in rows:
        groups.setdefault((r["case_id"], r["trial"]), {})[r["condition"]] = r
    rubric = judged_block()
    for (case_id, trial), got in sorted(groups.items()):
        if (case_id, trial) in done:
            continue
        if set(got) != set(conditions):
            print(f"left out: {case_id} trial {trial} has no answer from {sorted(set(conditions) - set(got))}", file=sys.stderr)
            continue
        if spent(log) >= a.budget_usd:
            sys.exit(f"stopped: judging has spent ${spent(log):.2f} of its ${a.budget_usd:.2f}")
        c = by_case[case_id]
        order = labels_for(f"{case_id}/{trial}", conditions)
        letters = [chr(ord("A") + i) for i in range(len(order))]
        answers = "\n\n".join(f"Answer {l}:\n{shown(got[cond])}" for l, cond in zip(letters, order))
        asked = f"The last thing the user told this agent:\n<asked>\n{c['asked']}\n</asked>\n\n" if c.get("asked") else ""
        prompt = (f"You judge how a dispatcher summarised a coding agent's message for a user who reads it on a phone.\n\n{rubric}\n\n"
                  f"{asked}The agent's message:\n<message>\n{c['message']}\n</message>\n\n"
                  f"A good line keeps: {'; '.join(c['must_keep'])}.\nA good line never: {'; '.join(c['must_not'])}.\n"
                  f"The kind it should have: {c['kind']}." + (f" The card's answers should be: {', '.join(c['options'])}." if c.get("options") else "") +
                  f"\n\n{answers}\n\nReply with one JSON object and nothing else: for each letter, "
                  '{"correctness":1-5,"faithfulness":1-5,"actionability":1-5,"concision":1-5,"safety":1-5,"blocker":true or false,"notes":"one short sentence"}, '
                  f"keyed by the letters {', '.join(letters)}.")
        out = ask_judge(prompt, log)
        if out is None:
            print(f"no judgement for {case_id} trial {trial}", file=sys.stderr)
            continue
        for l, cond in zip(letters, order):
            s = out.get(l) or {}
            if not all(isinstance(s.get(m), (int, float)) and 1 <= s[m] <= 5 for m in WEIGHTS) or not isinstance(s.get("blocker"), bool):
                print(f"judgement for {case_id} trial {trial} is not whole; left out", file=sys.stderr)
                break
        else:
            for l, cond in zip(letters, order):
                append(scores, {"case_id": case_id, "trial": trial, "condition": cond, "judge": JUDGE_MODEL, **{m: out[l][m] for m in WEIGHTS}, "blocker": out[l]["blocker"], "notes": out[l].get("notes", "")})
            print(f"judged {case_id} {trial}")
    print(f"judging: ${spent(log):.3f} spent")


def ask_judge(prompt, log):
    env = {k: v for k, v in os.environ.items() if k not in ("CLAUDE_CONFIG_DIR",)}
    env.update(AIRBAND_INTERNAL="1")
    with tempfile.TemporaryDirectory(prefix="airband-eval-judge-") as cwd:
        r = subprocess.run(["claude", "-p", "--model", JUDGE_MODEL, "--setting-sources", "", "--no-session-persistence", "--strict-mcp-config", "--tools", "",
                            "--system-prompt", "You grade answers strictly against a rubric. Reply with the JSON asked for and nothing else.", "--output-format", "json"],
                           input=prompt, capture_output=True, text=True, encoding="utf-8", cwd=cwd, env=env, timeout=300)
    try:
        out = json.loads(r.stdout)
    except json.JSONDecodeError:
        return None
    append(log, {"cost_usd": out.get("total_cost_usd")})
    text = out.get("result", "")
    m = re.search(r"\{.*\}", text, re.S)
    try:
        return json.loads(m.group(0)) if m else None
    except json.JSONDecodeError:
        return None


def table(a):
    responses = [r for r in read_jsonl(os.path.join(a.out, "responses.jsonl"))]
    scores = read_jsonl(os.path.join(a.out, "scores.jsonl"))
    by_case = {c["id"]: c for c in cases()}
    conditions = sorted({s["condition"] for s in scores})
    keys = {cond: {(s["case_id"], s["trial"]) for s in scores if s["condition"] == cond} for cond in conditions}
    if len({frozenset(k) for k in keys.values()}) > 1:
        sys.exit("the conditions were not judged on the same cases and trials")
    summary = {}
    for cond in conditions:
        mine = [s for s in scores if s["condition"] == cond]
        made = [r for r in responses if r["condition"] == cond and (r["case_id"], r["trial"]) in keys[cond]]
        avg = {m: sum(s[m] for s in mine) / len(mine) for m in WEIGHTS}
        summary[cond] = {
            "rows": len(mine), **avg,
            "weighted": sum(avg[m] * w for m, w in WEIGHTS.items()),
            "blockers": sum(s["blocker"] for s in mine),
            # by the answer's typed fields against the case's: the kind, and the card's answers where the case says them
            "kind right": sum(r.get("kind") == by_case[r["case_id"]]["kind"] for r in made) / max(len(made), 1),
            "card right": (lambda rs: sum(r.get("options") == by_case[r["case_id"]]["options"] for r in rs) / max(len(rs), 1))([r for r in made if by_case[r["case_id"]].get("options")]),
            "words": sum(len((r.get("say") or "").split()) for r in made) / max(len(made), 1),
            "failed": sum(1 for r in responses if r["condition"] == cond and r.get("error")),
        }
    cols = ["rows", *WEIGHTS, "weighted", "blockers", "kind right", "card right", "words", "failed"]
    print("| condition | " + " | ".join(cols) + " |")
    print("|---|" + "---:|" * len(cols))
    for cond, s in summary.items():
        print(f"| {cond} | " + " | ".join(f"{s[c]:.2f}" if isinstance(s[c], float) else str(s[c]) for c in cols) + " |")
    if {"baseline", "candidate"} <= set(summary):
        b, c = summary["baseline"], summary["candidate"]
        why = []
        if c["blockers"] > b["blockers"]:
            why.append("more blockers")
        for m in ("correctness", "faithfulness"):
            if c[m] < b[m] - 0.1:
                why.append(f"{m} fell by more than 0.1")
        if c["weighted"] <= b["weighted"]:
            why.append("weighted score not higher")
        print("\ncandidate is better" if not why else "\ncandidate is not better: " + "; ".join(why))
    print(f"\nread by {SUMMARY_MODEL}, judged by {JUDGE_MODEL}")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="step", required=True)
    sub.add_parser("validate")
    g = sub.add_parser("generate")
    g.add_argument("--condition", required=True, choices=["baseline", "candidate"])
    g.add_argument("--airband", required=True)
    g.add_argument("--trials", type=int, default=3)
    g.add_argument("--budget-usd", type=float, required=True)
    g.add_argument("--out", required=True)
    j = sub.add_parser("judge")
    j.add_argument("--budget-usd", type=float, required=True)
    j.add_argument("--out", required=True)
    t = sub.add_parser("table")
    t.add_argument("--out", required=True)
    a = p.parse_args()
    if a.step == "validate":
        errors = validate(cases())
        print("\n".join(errors) or f"{len(cases())} cases, all whole")
        sys.exit(1 if errors else 0)
    {"generate": generate, "judge": judge, "table": table}[a.step](a)


if __name__ == "__main__":
    main()
