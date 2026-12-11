#!/usr/bin/env python3
"""Replay the fictional Northway Parts demo scenes against a throwaway local airband tower.

Starts an isolated airband tower in a temporary folder (never touching ~/.airband or any running tower),
prints a direct pairing link for a dev phone, Mac, or Windows client, and feeds realistic multi-agent
events so you can film demos or try voice/markup flows with zero personal data on screen.

Usage:
    python3 tools/demo-replay.py                          # interactive: press Enter for each scene
    python3 tools/demo-replay.py --list                   # list all available scene ids
    python3 tools/demo-replay.py --only permission-deploy # replay only selected scene id(s)
    python3 tools/demo-replay.py --auto                   # auto-paced playback (every 4s)
    python3 tools/demo-replay.py --bin ./airband          # point at a specific airband binary
"""
import argparse, json, os, shutil, signal, socket, struct, subprocess, sys, tempfile, threading, time
import urllib.error, urllib.parse, urllib.request, uuid, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
SCENES_FILE = os.path.join(HERE, "demo-scenes.json")
EXE = ".exe" if os.name == "nt" else ""


def find_binary(explicit=None):
    if explicit:
        return explicit
    candidates = []
    if os.environ.get("CARGO_TARGET_DIR"):
        t = os.environ["CARGO_TARGET_DIR"]
        candidates += [os.path.join(t, "release", "airband" + EXE), os.path.join(t, "debug", "airband" + EXE)]
    candidates += [
        os.path.join(ROOT, "target", "release", "airband" + EXE),
        os.path.join(ROOT, "target", "debug", "airband" + EXE),
    ]
    found = shutil.which("airband")
    if found:
        candidates.append(found)
    for c in candidates:
        if os.path.isfile(c):
            return c
    sys.exit("Could not find an airband binary. Build with `cargo build --release -p airband-cli` or pass --bin.")


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def write_png(path, width, height, pixels):
    """Write an RGBA pixel buffer (bytes of length width*height*4) as a valid PNG using stdlib only."""
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        raw.extend(pixels[y * stride:(y + 1) * stride])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(bytes(raw), 6)) + chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)


def make_mock_screenshot(path, fixed=False):
    """Draw a clean fictional mobile product page (brake-pad-7741) before or after fixing button overlap."""
    w, h = 240, 420
    buf = bytearray(w * h * 4)

    def rect(x0, y0, x1, y1, r, g, b):
        for y in range(max(0, y0), min(h, y1)):
            row = y * w * 4
            for x in range(max(0, x0), min(w, x1)):
                i = row + x * 4
                buf[i:i + 4] = bytes((r, g, b, 255))

    rect(0, 0, w, h, 242, 242, 238)        # page background
    rect(0, 0, w, 46, 18, 20, 22)          # top bar
    rect(18, 18, 124, 28, 244, 244, 240)   # brand title placeholder
    rect(18, 62, 222, 198, 205, 208, 204)  # product photo box
    rect(72, 92, 168, 168, 142, 146, 148)  # brake pad silhouette
    rect(18, 214, 176, 230, 20, 22, 24)    # title line
    rect(18, 238, 110, 252, 90, 94, 98)    # price line
    # fitment badge
    rect(18, 266, 222, 304, 221, 245, 234)
    rect(30, 280, 152, 290, 18, 146, 91)
    # specs lines
    rect(18, 318, 204, 326, 178, 180, 176)
    rect(18, 334, 164, 342, 178, 180, 176)
    if fixed:
        # Clean full-width Add to Cart button with generous padding
        rect(18, 360, 222, 400, 61, 220, 151)
        rect(78, 376, 162, 384, 11, 11, 12)
    else:
        # Clipped / cramped button overlapping the spec/badge edge
        rect(18, 294, 154, 330, 61, 220, 151)
        rect(40, 308, 130, 316, 11, 11, 12)
    write_png(path, w, h, buf)


def http_json(method, url, token, body=None, timeout=30):
    data = None if body is None else json.dumps(body).encode("utf-8")
    headers = {"Authorization": f"Bearer {token}", "Content-Type": "application/json"}
    req = urllib.request.Request(url, data=data, method=method, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            raw = r.read()
            return r.status, json.loads(raw) if raw else {}
    except urllib.error.HTTPError as e:
        raw = e.read()
        return e.code, json.loads(raw) if raw else {}
    except (urllib.error.URLError, OSError):
        return 0, {}


def handle_deliver_callback(inbox_dir):
    """Invoked by the throwaway tower when the user replies to a fake agent."""
    agent_id = os.environ.get("AIRBAND_AGENT_ID", "unknown")
    text = sys.stdin.read().strip()
    os.makedirs(inbox_dir, exist_ok=True)
    record = {"agent": agent_id, "text": text, "at": time.time()}
    out = os.path.join(inbox_dir, f"{int(time.time() * 1000)}-{uuid.uuid4().hex[:6]}.json")
    with open(out, "w", encoding="utf-8") as f:
        json.dump(record, f)


def agent_payload(agent, inbox_dir, proj_dir):
    return {
        "id": agent["id"],
        "harness": agent["harness"],
        "cwd": os.path.join(proj_dir, agent["team"]),
        "name": agent["name"],
        "deliver": {
            "kind": "command",
            "argv": [sys.executable, os.path.abspath(__file__), "--deliver", inbox_dir],
        },
    }


def post_event(base, token, agent_obj, event):
    doc = {
        "schema": "airband.agent/1",
        "id": uuid.uuid4().hex,
        "agent": agent_obj,
        "event": event,
    }
    return http_json("POST", f"{base}/v1/agent/events", token, doc)


def run_permission_wait(base, token, agent_obj, scene, on_settled):
    body = {
        "schema": "airband.agent/1",
        "agent": agent_obj,
        "what": scene.get("what", scene.get("question", "")),
        "detail": scene.get("detail", ""),
    }
    if scene["type"] == "question":
        body["question"] = {
            "text": scene["question"],
            "choices": scene["choices"],
            "multiple": bool(scene.get("multiple", False)),
        }
    code, res = http_json("POST", f"{base}/v1/agent/permission", token, body)
    if code != 200 or not res.get("id"):
        if res.get("state") == "nobody":
            print("  (no paired client connected yet — pair a client first so question/permission cards appear)", flush=True)
        else:
            print(f"  (permission prompt returned {code}: {res})", flush=True)
        return
    req_id = res["id"]
    deadline = time.time() + 180
    while time.time() < deadline:
        c, st = http_json("GET", f"{base}/v1/agent/permission/{req_id}?wait=15", token, timeout=25)
        state = st.get("state")
        if state in ("allow", "deny", "gone", "nobody"):
            picked = st.get("picked") or []
            answer = ", ".join(picked) if picked else (st.get("message") or state)
            on_settled(state, answer)
            return
        if c == 0:
            return


def main():
    parser = argparse.ArgumentParser(description="Replay fictional Northway Parts scenes on a throwaway tower.")
    parser.add_argument("--bin", dest="binary", help="Path to the airband executable.")
    parser.add_argument("--auto", action="store_true", help="Auto-advance scenes without waiting for Enter.")
    parser.add_argument("--delay", type=float, default=4.0, help="Seconds between scenes in --auto mode.")
    parser.add_argument("--list", action="store_true", help="List all available scene ids and exit.")
    parser.add_argument("--only", nargs="+", help="Replay only the named scene id(s).")
    parser.add_argument("--station", default="MacBook", help="Computer display name (default: MacBook).")
    parser.add_argument("--deliver", help=argparse.SUPPRESS)
    args = parser.parse_args()

    if args.deliver:
        handle_deliver_callback(args.deliver)
        return

    with open(SCENES_FILE, encoding="utf-8") as f:
        data = json.load(f)

    if args.list:
        for sc in data["scenes"]:
            kind = "multi-select" if sc.get("multiple") else sc["type"]
            print(f"  {sc['id']:26s} [{kind:12s}] {sc['title']}")
        return

    scenes = data["scenes"]
    if args.only:
        wanted = set(args.only)
        scenes = [sc for sc in scenes if sc["id"] in wanted]
        if not scenes:
            sys.exit(f"No matching scene ids in {args.only}. Run with --list to see available ids.")

    binary = find_binary(args.binary)

    work = tempfile.mkdtemp(prefix="airband-demo-")
    home = os.path.join(work, "home")
    airdir = os.path.join(home, ".airband")
    inbox = os.path.join(work, "inbox")
    proj = os.path.join(work, "projects")
    shots = os.path.join(work, "shots")
    for d in (airdir, inbox, proj, shots):
        os.makedirs(d, exist_ok=True)
    for a in data["agents"]:
        os.makedirs(os.path.join(proj, a["team"]), exist_ok=True)

    shot_files = {
        "before": os.path.join(shots, "part-page-before.png"),
        "after": os.path.join(shots, "part-page-after.png"),
    }
    make_mock_screenshot(shot_files["before"], fixed=False)
    make_mock_screenshot(shot_files["after"], fixed=True)

    port = free_port()
    own_token = "demo-own-" + uuid.uuid4().hex[:12]
    radio_token = "demo-radio-" + uuid.uuid4().hex[:12]
    cfg = {
        "port": port,
        "token": own_token,
        "radio_token": radio_token,
        "station": args.station,
        "relay": None,
        "lan": False,
        "summarizer": {"kind": "none"},
    }
    with open(os.path.join(airdir, "config.json"), "w", encoding="utf-8") as f:
        json.dump(cfg, f)

    moved = {
        "CLAUDE_CONFIG_DIR", "CODEX_HOME", "XDG_CONFIG_HOME",
        "XDG_DATA_HOME", "XDG_STATE_HOME", "CLAUDE_SECURESTORAGE_CONFIG_DIR",
    }
    env = {k: v for k, v in os.environ.items() if k not in moved}
    env["HOME"] = home
    env["USERPROFILE"] = home
    env["AIRBAND_STAND_IN_NO_PRIVATE_NETWORK"] = "1"

    log_path = os.path.join(work, "tower.log")
    log_f = open(log_path, "wb")
    proc = subprocess.Popen([binary, "run"], env=env, stdout=log_f, stderr=subprocess.STDOUT)
    base = f"http://127.0.0.1:{port}"
    stop = threading.Event()

    def cleanup(*_):
        stop.set()
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=4)
            except subprocess.TimeoutExpired:
                proc.kill()
        log_f.close()
        shutil.rmtree(work, ignore_errors=True)

    signal.signal(signal.SIGINT, lambda *_: (cleanup(), sys.exit(0)))
    try:
        # Wait for the throwaway tower to come up
        for _ in range(80):
            code, _ = http_json("GET", f"{base}/v1/status", own_token, timeout=2)
            if code == 200:
                break
            time.sleep(0.15)
        else:
            sys.exit(f"Throwaway tower did not start. See {log_path}")

        # Ask the throwaway tower binary itself to produce a valid pairing link & QR code.
        paired = subprocess.run([binary, "pair", "demo"], env=env, capture_output=True, text=True)
        pair_output = (paired.stdout or paired.stderr or "").strip()
        print("\n=== Northway Parts throwaway demo tower is running ===")
        print(f"Isolated temp home: {home}  (your real ~/.airband is untouched)")
        if pair_output:
            print(f"\n{pair_output}\n")
        else:
            print(f"Tower listening on {base} (radio token: {radio_token})\n")

        agents_by_id = {a["id"]: a for a in data["agents"]}
        pending_reply = {}

        # Watch inbox for live replies from the user and fire follow-up turns
        def watch_inbox():
            seen = set()
            while not stop.is_set():
                for name in sorted(os.listdir(inbox)):
                    if name in seen or not name.endswith(".json"):
                        continue
                    seen.add(name)
                    try:
                        with open(os.path.join(inbox, name), encoding="utf-8") as f:
                            rec = json.load(f)
                    except OSError:
                        continue
                    aid, txt = rec["agent"], rec["text"]
                    print(f"  <- You replied to {aid}: {txt!r}", flush=True)
                    follow = pending_reply.pop(aid, None)
                    if follow and aid in agents_by_id:
                        ag = agent_payload(agents_by_id[aid], inbox, proj)
                        post_event(base, own_token, ag, {"type": "working"})
                        time.sleep(follow.get("delay", 1.5))
                        if follow.get("picture") in shot_files:
                            post_event(base, own_token, ag, {"type": "picture", "path": shot_files[follow["picture"]], "shown": True})
                        post_event(base, own_token, ag, {"type": "said", "kind": follow.get("kind", "report"), "text": follow["text"]})
                        print(f"  -> {agents_by_id[aid]['short']} replied.", flush=True)
                time.sleep(0.25)

        threading.Thread(target=watch_inbox, daemon=True).start()

        # Check in all demo agents with realistic models & activities
        for a in data["agents"]:
            ag = agent_payload(a, inbox, proj)
            post_event(base, own_token, ag, {"type": "checkin"})
            if a.get("model"):
                ev = {"type": "model", "name": a["model"]}
                if a.get("effort"):
                    ev["effort"] = a["effort"]
                post_event(base, own_token, ag, ev)
            if a.get("activity"):
                post_event(base, own_token, ag, {"type": "activity", "text": a["activity"]})

        if not args.auto:
            input("Pair your client, then press Enter to play Scene 1 (Ctrl+C to quit)...")

        for scene in scenes:
            ag = agent_payload(agents_by_id[scene["agent"]], inbox, proj)
            print(f"\n[{scene['title']}]", flush=True)
            if scene["type"] == "said":
                if scene.get("on_reply"):
                    pending_reply[scene["agent"]] = scene["on_reply"]
                post_event(base, own_token, ag, {"type": "said", "kind": scene.get("kind", "report"), "text": scene["text"]})
            elif scene["type"] == "picture":
                if scene.get("on_reply"):
                    pending_reply[scene["agent"]] = scene["on_reply"]
                post_event(base, own_token, ag, {"type": "picture", "path": shot_files[scene["picture"]], "shown": True})
                post_event(base, own_token, ag, {"type": "said", "kind": scene.get("kind", "report"), "text": scene["text"]})
            elif scene["type"] in ("question", "permission"):
                def settled(state, answer, sc=scene, ag_obj=ag):
                    print(f"  <- Settled ({state}): {answer!r}", flush=True)
                    follow = sc.get("on_allow") if state == "allow" else sc.get("on_deny") if state == "deny" else sc.get("on_reply")
                    if not follow:
                        follow = sc.get("on_reply")
                    if follow:
                        post_event(base, own_token, ag_obj, {"type": "working"})
                        time.sleep(follow.get("delay", 1.5))
                        reply_text = follow["text"].replace("{answer}", answer or state)
                        post_event(base, own_token, ag_obj, {"type": "said", "kind": follow.get("kind", "report"), "text": reply_text})
                threading.Thread(target=run_permission_wait, args=(base, own_token, ag, scene, settled), daemon=True).start()
            elif scene["type"] == "stopped":
                ev = {"type": "stopped", "ended": "failed", "why": scene["why"], "failure": scene["failure"]}
                if scene.get("resets"):
                    ev["resets"] = scene["resets"]
                post_event(base, own_token, ag, ev)

            if args.auto:
                time.sleep(args.delay)
            else:
                input("Press Enter for next scene (or interact on your phone first)...")

        print("\nAll demo scenes played. Keep interacting or press Enter / Ctrl+C to shut down the throwaway tower.")
        if not args.auto:
            input()
    finally:
        cleanup()


if __name__ == "__main__":
    main()
