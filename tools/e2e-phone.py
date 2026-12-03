#!/usr/bin/env python3
"""End to end, for the phone: the app's own radio core (its Desk), in the simulator, against a tower and a relay
on this machine.

    export CARGO_TARGET_DIR=target/stand-ins
    cargo build --release -p airband-cli -p airband-relay --features airband-cli/stand-ins && tools/e2e-phone.py
                                                       a few minutes the first time (the app is built), no model calls

Listening (ListeningEndToEndTests): a recording of this Mac's voice is given to the app's core as its microphone
would give it. The listening model on the phone is fetched from the catalogue's address and run by the app's own
engine on the simulator's CPU; every listening service in the catalogue is stood in for on this machine by
tools/stand_ins/listening.py, each speaking its own protocol, which the phone's core reaches in their place only
because the app is built for this run with the `stand-ins` feature (into the stand-ins target folder alone).

A relay and a tower in a throwaway folder (tools/harness.py), with a stand-in agent that answers what it is given
(tools/stand_ins/agent.py); a simulator made for this run alone and deleted at the end, so no pairing of his is
ever on it. The checks themselves are XCTests in the app (apps/apple/EndToEnd), run with `xcodebuild test`: it
pairs from a fresh link, sees the computer's name and picture, types to the agent and gets its answer in the chat,
sees two agents started meanwhile in a new team (one of them renamed) in its list at once, and with the relay gone
has what it typed wait and go once the relay is back. What only the computer's side can do (a new pairing link,
the relay stopped and started, what the agent was given) the test asks of this script over a small local HTTP
server: its routes are written once, in apps/apple/EndToEnd/control.json, which this script serves and the tests
read. What each test came to is read from xcodebuild's result bundle, as data.

Notifications: the relay is given a signing key made for this run (never a real one) and a stand-in for the
push service on this machine. What the relay hands that stand-in, headers and payload exactly as they would go
to the push service, is delivered to the simulator with `xcrun simctl push`, and the test opens the same payload
with the extension's own code (the simulator runs no extension for a push it is handed). It checks what was
shown for a report, a question, a request for leave, a request for leave too long to allow unread, and one no
pairing on the phone can open. And a notification's life: a report pushed, then a question from the same agent
that takes its place, which takes the report's notification down (under the same tag); opened from the
question's notification, the app follows the chat to it and shows it in the words the notification had, and
the reading-aloud queue reads those same words, with only who said it in front. A question asked while reading
aloud is on, heard and not answered, is read again as a reminder in those same words, and read to him before he
answers it in them too.
"""
import http.server, json, os, shutil, subprocess, sys, threading, urllib.parse, wave

import harness, wire
from harness import Suite, Stop, until
from stand_ins import agent as stand_in
from stand_ins.listening import Listening
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import ec

ROOT = harness.ROOT
TARGET = os.path.dirname(os.path.dirname(harness.BIN))
wire.require_stand_ins(harness.BIN)
END_TO_END = os.path.join(ROOT, "apps", "apple", "EndToEnd")
with open(os.path.join(END_TO_END, "control.json")) as f:
    CONTRACT = json.load(f)
ASKS = CONTRACT["asks"]
DERIVED = os.environ.get("AIRBAND_E2E_DERIVED", os.path.join(TARGET, "phone-e2e-derived"))
# What the simulator keeps (gigabytes) lives in a disk image next to the build, not on the Mac's own disk: a cache
# kept from run to run, as the build is. An APFS image, so it works on any drive: Core ML will not load a model
# from exFAT.
SIMS_IMAGE = os.environ.get("AIRBAND_E2E_SIMS", os.path.join(TARGET, "phone-e2e-sims.sparsebundle"))
STAND_IN = os.path.join(ROOT, "tools", "stand_ins", "agent.py")


def route_of(method, path):
    """Which of the contract's routes a request is, and what fills its `{x}` parts and its query."""
    parsed = urllib.parse.urlsplit(path)
    asked = parsed.path.strip("/").split("/")
    for name, r in CONTRACT["routes"].items():
        parts = r["path"].split("/")
        if r["method"] != method or len(parts) != len(asked):
            continue
        filled = {}
        for want, got in zip(parts, asked):
            if want.startswith("{") and want.endswith("}"):
                filled[want[1:-1]] = urllib.parse.unquote(got)
            elif want != got:
                break
        else:
            return name, {**filled, **dict(urllib.parse.parse_qsl(parsed.query))}
    return None, {}


with Suite("phone") as s:
    heard_file = os.path.join(s.work, "heard.jsonl")
    project = s.folder("shop")
    # a signing key made for this run alone, and the stand-in push service on this machine
    push_key = ec.generate_private_key(ec.SECP256R1()).private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()).decode()
    # what the relay handed the push service, in order, and the simulator they are handed to
    pushes, state = [], {"sim": None, "newest": None, "radios": 0}
    # the relay may send two at once (a line and the one it takes down): handed to the simulator in the order they came
    handing = threading.Lock()

    class Apns(http.server.BaseHTTPRequestHandler):
        """The push service, as the relay speaks to it: each notification is kept and handed to the simulator."""
        protocol_version = "HTTP/1.1"

        def log_message(self, *args):
            pass

        def do_POST(self):
            body = self.rfile.read(int(self.headers.get("content-length", 0)))
            push = {"to": self.path.rsplit("/", 1)[-1], "push_type": self.headers.get("apns-push-type"), "priority": self.headers.get("apns-priority"),
                    "topic": self.headers.get("apns-topic"), "collapse": self.headers.get("apns-collapse-id"), "payload": json.loads(body), "delivered": False}
            with handing:
                path = os.path.join(s.work, f"push-{len(pushes)}.apns")
                # as Apple would hand it to the phone; the app is named on the command line
                with open(path, "wb") as f:
                    f.write(body)
                pushes.append(push)
                # accepted at once, as Apple does; the simulator is handed it after
                self.send_response(200)
                self.send_header("content-length", "0")
                self.end_headers()
                self.wfile.flush()
                done = subprocess.run(["xcrun", "simctl", "push", state["sim"], CONTRACT["app"], path], capture_output=True, text=True, timeout=120) if state["sim"] else None
            push["delivered"] = bool(done and done.returncode == 0)
            if done and done.returncode != 0:
                print(f"simctl push: {done.stderr.strip()}", flush=True)

    apns = s.serve(Apns)
    relay = s.relay(APNS_KEY=push_key, APNS_KEY_ID="E2EKEY0001", APNS_TEAM_ID="E2ETEAM001", APNS_TOPIC=CONTRACT["app"], APNS_HOST=f"http://127.0.0.1:{apns.server_address[1]}").start()
    # through the relay only, as in tools/e2e-relay.py: the phone is given no address of the tower's own. A request
    # asked early waits through the whole test: one that gave up would send a notification of its own.
    tower = s.tower(station=CONTRACT["computer"], relay=relay.base, permission_wait=600,
                    env={"AIRBAND_STAND_IN_NO_PRIVATE_NETWORK": "1", "AIRBAND_REMIND_SECONDS": str(CONTRACT["remindSeconds"])}).start()
    s.must("the stand-in agent checks in", tower.run("report", "--id", "a1", "--harness", "script", "--cwd", project, "--deliver-command",
                                                     json.dumps([sys.executable, STAND_IN, "deliver", harness.BIN, "a1", project, heard_file]), "checkin").returncode == 0)
    model = subprocess.run(["sysctl", "-n", "hw.model"], capture_output=True, text=True).stdout.strip()
    # the shape the catalogue gives this computer's model, as the phone is to show it: "" when no row lists it
    machines = os.path.join(ROOT, "catalog", "machines")
    rows = [json.load(open(os.path.join(machines, f))) for f in sorted(os.listdir(machines))]
    shape = next((r["shape"] for r in rows if model in r["models"]), "")
    pairing_lock = threading.Lock()
    radio = lambda method, path, body=None, presence=None: tower.http(method, path, body, radio="car", timeout=40, headers={wire.PRESENCE_HEADER: json.dumps(presence or {"on_call": False, "showing_chat": False})})[1]
    ON = {"on_call": True, "showing_chat": False}

    def asked(kind):
        """The agent `kind` names says, asks or asks for leave, as the contract has it."""
        a = ASKS[kind]
        return tower.run("report", "--id", a["agent"], "--harness", "script", "--cwd", project, *a["report"], a["words"], timeout=120)

    def heard_and_ready(line):
        radio("POST", wire.path("Heard"), {"id": line}, ON)
        radio("POST", wire.path("Ready"), {}, ON)

    def until_handed(line, also=None):
        """Take what the reading-aloud queue hands this radio until this line, each other one heard: the line.
        Each request is held open by the tower until there is something, so nothing here waits for a while."""
        for _ in range(12):
            t = radio("GET", wire.path("Next"), presence=ON)
            if t and also is not None:
                also.append(t)
            if t and t["id"] == line:
                return t
            if t:
                heard_and_ready(t["id"])
        raise RuntimeError(f"line {line} was never handed")

    def aloud(line):
        """Reading aloud on, on a radio of the computer's own: each transmission handed, in order, until this
        line, what comes before it heard, as a car would. Then off again."""
        handed = []
        try:
            first = radio("GET", wire.path("Next") + "?joined=true", presence=ON)
            if first:
                handed.append(first)
                if first["id"] == line:
                    return handed
                heard_and_ready(first["id"])
            until_handed(line, handed)
        finally:
            radio("POST", wire.path("Presence"), {"on_call": False, "showing_chat": False})
        return handed

    def reminded(kind):
        """Reading aloud on; the agent asks this question; it is heard and not answered; taken again when it is read
        as a reminder. The transmission first handed, the reminder, and the question as it is read to him before he
        answers it (`part=asked`)."""
        try:
            # on the call before it is asked: only what is asked since he joined is owed a reminder
            radio("POST", wire.path("Presence"), ON, ON)
            if asked(kind).returncode != 0:
                raise RuntimeError(f"{kind} was not asked")
            agent = ASKS[kind]["agent"]
            line = next(m["id"] for m in reversed(radio("GET", wire.path("Feed") + "?since=0", presence=ON)["messages"]) if m.get("agent") == agent and m.get("kind") == "needs-you")
            first = until_handed(line)
            heard_and_ready(line)
            # read again once the reminder is due: the tower holds the request open until then
            again = until_handed(line)
            heard_and_ready(line)
            spoken = radio("GET", wire.path("Message", id=line) + "?form=spoken&part=asked", presence=ON)["text"]
        finally:
            radio("POST", wire.path("Presence"), {"on_call": False, "showing_chat": False})
        return {"first": first, "again": again, "asked": spoken}

    def pair():
        """A new pairing, served through the relay before its link is handed over: the tower takes it up on its next
        look at its settings."""
        state["radios"] += 1
        made = tower.run("pair", f"sim-{state['radios']}")
        links = [w for w in made.stdout.split() if w.startswith("airband:")]
        if not links:
            return 500, {"wrong": "airband pair gave no link"}
        link = links[-1]
        channel = wire.keys_of(link)["channel"]
        if not until(lambda: tower.link(channel) == "relay", 40):
            return 500, {"wrong": f"the tower does not serve the new pairing through the relay (it says {tower.link(channel)})"}
        state["newest"] = channel
        carried = dict(urllib.parse.parse_qsl(link.split("?", 1)[1]))
        return 200, {"link": link, "name": CONTRACT["computer"], "model": model, "shape": shape, "carried": {"name": carried.get("name", ""), "model": carried.get("model", "")}}

    def agent_event(q):
        """An agent of his checks in, in a folder of this run's (a team of its own), is renamed by him, or signs off:
        as a session he starts in a terminal, names, and ends reports itself."""
        folder = s.folder(q["folder"])
        titled = ["--title", q["title"]] if q.get("title") else []
        done = tower.run("report", "--id", q["id"], "--harness", "script", "--cwd", folder, *titled, "signoff" if q.get("gone") else "checkin")
        return (200 if done.returncode == 0 else 500), {"ok": done.returncode == 0}

    def relay_act(act):
        if act == "stop":
            relay.stop()
        elif act == "start":
            relay.start()
        else:
            return 404, {"wrong": act}
        return 200, {"listening": relay.healthy()}

    services = Listening("")
    s.on_end(services.shutdown)

    def answer_of(name, q):
        """What the computer's side answers each route with."""
        if name == "pair":
            with pairing_lock:
                return pair()
        if name == "relay":
            return relay_act(q["act"])
        if name == "agent":
            return agent_event(q)
        if name == "ask":
            if q["kind"] not in ASKS:
                return 404, {"wrong": q["kind"]}
            # a request for leave waits for his answer, so it is asked on a thread of its own
            threading.Thread(target=asked, args=(q["kind"],), daemon=True).start()
            return 200, {"asked": q["kind"]}
        if name == "wakeable":
            return 200, {"wakeable": bool(state["newest"] and (tower.paired(state["newest"]) or {}).get("wakeable"))}
        if name == "pushes":
            return 200, pushes
        if name == "heard":
            return 200, stand_in.given(heard_file)
        if name == "aloud":
            return 200, aloud(q["line"])
        if name == "reminded":
            return (200, reminded(q["kind"])) if q["kind"] in ASKS else (404, {"wrong": q["kind"]})
        if name == "listening":
            with services.lock:
                return 200, services.seen
        if name == "services":
            return 200, {"providers": services.providers()}
        return 404, {"wrong": name}

    class Control(http.server.BaseHTTPRequestHandler):
        """What the test asks of the computer's side: the routes apps/apple/EndToEnd/control.json lists."""

        def log_message(self, *args):
            pass

        def handle_one(self, method):
            name, q = route_of(method, self.path)
            try:
                status, body = answer_of(name, q) if name else (404, {"wrong": self.path})
            except Exception as e:  # the test is told what went wrong here, and fails on it
                status, body = 500, {"wrong": f"{type(e).__name__}: {e}"}
            fields = CONTRACT["routes"].get(name, {}).get("answer")
            if status == 200 and fields is not None and sorted(body) != sorted(fields):
                status, body = 500, {"wrong": f"{name} answered {sorted(body)}, not what control.json says: {sorted(fields)}"}
            raw = json.dumps(body).encode()
            self.send_response(status)
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def do_GET(self):
            self.handle_one("GET")

        def do_POST(self):
            self.handle_one("POST")

    control = s.serve(Control)

    # the newest iOS this Xcode has, and a simulator of its own on it: an iPhone it supports, or the one asked for
    simctl = lambda *what: json.loads(subprocess.run(["xcrun", "simctl", "list", *what, "-j"], capture_output=True, text=True, check=True).stdout)
    runtimes = [r for r in simctl("runtimes")["runtimes"] if r["platform"] == "iOS" and r["isAvailable"]]
    s.must("this Mac has an iOS simulator runtime", runtimes)
    runtime = max(runtimes, key=lambda r: tuple(int(p) for p in r["version"].split(".")))
    iphones = [t["identifier"] for t in runtime["supportedDeviceTypes"] if t.get("productFamily") == "iPhone"]
    sim_type = os.environ.get("AIRBAND_E2E_SIMULATOR") or (iphones[-1] if iphones else None)
    s.must(f"iOS {runtime['version']} has the iPhone to run on", sim_type in iphones, f"{sim_type} is not one of {iphones}")
    if not os.path.isdir(SIMS_IMAGE):
        subprocess.run(["hdiutil", "create", "-size", "60g", "-type", "SPARSEBUNDLE", "-fs", "APFS", "-volname", "airband-e2e-sims", SIMS_IMAGE], check=True, capture_output=True)
    sims = s.folder("sims")
    subprocess.run(["hdiutil", "attach", "-nobrowse", "-mountpoint", sims, SIMS_IMAGE], check=True, capture_output=True)
    s.on_end(lambda: subprocess.run(["hdiutil", "detach", sims], capture_output=True))
    sim = subprocess.run(["xcrun", "simctl", "create", "airband-e2e-" + os.urandom(4).hex(), sim_type, runtime["identifier"]], capture_output=True, text=True, check=True).stdout.strip()
    state["sim"] = sim

    def end_sim():
        # what the app logged of its own (codes and ids only), for a failure
        shown = subprocess.run(["xcrun", "simctl", "spawn", sim, "log", "show", "--last", "1h", "--style", "compact", "--predicate", 'eventMessage CONTAINS "airband:"'], capture_output=True, text=True)
        with open(os.path.join(s.work, "app.log"), "w") as f:
            f.write(shown.stdout + shown.stderr)
        subprocess.run(["xcrun", "simctl", "shutdown", sim], capture_output=True)
        subprocess.run(["xcrun", "simctl", "delete", sim], capture_output=True)
        shutil.rmtree(os.path.join(sims, sim), ignore_errors=True)

    s.on_end(end_sim)
    # its data (what fills up) in the image; xcodebuild reaches only simulators in the usual set, so the device
    # stays listed there (deleted at the end), and its data folder points into the image
    data = os.path.expanduser(f"~/Library/Developer/CoreSimulator/Devices/{sim}/data")
    kept = os.path.join(sims, sim)
    shutil.move(data, kept)
    os.symlink(kept, data)
    # no Siri and no dictation: nothing here uses Apple's speech recognition, and left on, a new simulator fetches
    # gigabytes of its assets
    subprocess.run(["xcrun", "simctl", "boot", sim], check=True, capture_output=True)
    for key in ("Assistant Enabled", "Dictation Enabled"):
        subprocess.run(["xcrun", "simctl", "spawn", sim, "defaults", "write", "com.apple.assistant.support", key, "-bool", "false"], capture_output=True)
    subprocess.run(["xcrun", "simctl", "spawn", sim, "defaults", "write", "com.apple.keyboard.preferences", "KeyboardDictationEnabled", "-bool", "false"], capture_output=True)
    # the Rust core for the simulator, the Swift it is reached by, and the Xcode project
    built = subprocess.run([os.path.join(ROOT, "scripts", "build-apple.sh")], env=dict(os.environ, CARGO_TARGET_DIR=TARGET, AIRBAND_STAND_INS="1"), stdout=open(s.log("build"), "w"), stderr=subprocess.STDOUT)
    s.must("the app is built for the simulator, with the stand-ins", built.returncode == 0)
    # what he says to the listening checks (ListeningEndToEndTests): this Mac's own voice saying it, as the
    # microphone gives it to the core (16 kHz, 16-bit, mono, no header)
    words = "please ship the new build to the store today"
    aiff, wav, speech = (os.path.join(s.work, f) for f in ("speech.aiff", "speech.wav", "speech.pcm"))
    subprocess.run(["say", "-o", aiff, words], check=True)
    subprocess.run(["afconvert", "-f", "WAVE", "-d", "LEI16@16000", "-c", "1", aiff, wav], check=True)
    with wave.open(wav) as w, open(speech, "wb") as f:
        f.write(w.readframes(w.getnframes()))
    # every listening service in the catalogue, stood in for on this machine, each saying those words
    services.words = words.split()
    test_env = dict(os.environ, TEST_RUNNER_AIRBAND_E2E_CONTROL=f"http://127.0.0.1:{control.server_address[1]}", TEST_RUNNER_AIRBAND_E2E_SPEECH=speech, TEST_RUNNER_AIRBAND_E2E_SPEECH_WORDS=words,
                    TEST_RUNNER_AIRBAND_STAND_IN_HOSTS=services.hosts())
    print(f"The phone's core in a simulator of its own (iOS {runtime['version']}), against this run's tower and relay", flush=True)
    results = os.path.join(s.work, "tests.xcresult")
    r = subprocess.run(["xcodebuild", "test", "-project", os.path.join(ROOT, "apps", "apple", "Airband.xcodeproj"), "-scheme", "AirbandEndToEnd", "-destination", f"id={sim}",
                        "-derivedDataPath", DERIVED, "-resultBundlePath", results, "-collect-test-diagnostics", "never", f"AIRBAND_RUST_TARGET={TARGET}"],
                       env=test_env, stdout=open(s.log("xcodebuild"), "w"), stderr=subprocess.STDOUT)
    # what XCTest came to, each test by name, as the result bundle has it
    read = subprocess.run(["xcrun", "xcresulttool", "get", "test-results", "tests", "--path", results], capture_output=True, text=True)
    s.must("xcodebuild left a result bundle that can be read", read.returncode == 0 and os.path.isdir(results), f"xcodebuild ended with {r.returncode}")

    def cases(nodes):
        for n in nodes:
            if n.get("nodeType") == "Test Case":
                yield n
            yield from cases(n.get("children", []))

    def failures(node):
        return [c.get("name", "") for c in node.get("children", []) if c.get("nodeType") == "Failure Message"]

    ran = list(cases(json.loads(read.stdout).get("testNodes", [])))
    s.check("the phone's tests ran", ran)
    for case in ran:
        s.check(case.get("nodeIdentifier") or case.get("name"), case.get("result") == "Passed", "; ".join(failures(case)))
    s.check("xcodebuild test ended well", r.returncode == 0, f"it ended with {r.returncode}")
