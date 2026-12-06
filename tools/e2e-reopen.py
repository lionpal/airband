#!/usr/bin/env python3
"""How long the app takes to show what was said while it was away: the app itself, in a simulator, against a tower
and a relay on this machine, timed from the moment it is brought forward or launched to the moment the newest
message is drawn.

    export CARGO_TARGET_DIR=target/stand-ins
    cargo build --release -p airband-cli -p airband-relay --features airband-cli/stand-ins && tools/e2e-reopen.py
                                                       a few minutes the first time (the app is built), no model calls

For each way the phone can reach the computer (through the relay alone; straight, on this network; and with an
address of the computer's first that nothing answers at, as a phone away from his network has), the app is
paired and opened, then each of these, a few times over:

  resumed   put in the background (another app opened) and suspended as iOS suspends it (its process stopped:
            the simulator does not), new messages said, brought forward again within the time the app takes its
            open request to be still alive (a few seconds)
  returned  the same, brought forward after longer than that (40 seconds)
  launched  ended, new messages said, launched again

What is timed: from the command that brings the app forward or launches it, to the app's own log saying the newest
message is drawn (`-airband.devTimings`, a development build's switch: it logs the steps of opening and the id of
the newest message drawn, nothing anyone said; and when the system started its process, so the time before the
app's own code runs is told apart). The relay is reached through a stand-in for the internet that holds
each piece of what passes for a while each way (AIRBAND_E2E_RELAY_DELAY_MS, 75 by default), both for the phone and
the computer, as a relay far away is.

A relay and a tower in a throwaway folder, each on a port nothing else is on, with a stand-in agent; a simulator
made for this run alone (tools/simulator.py: only with room to spare on the Mac's disk, Spotlight off inside it, its
data in a disk image next to the build, the disk watched while it runs) and deleted however the run ends, so no
pairing of his is ever on it. Prints a table of the times,
and with --json the numbers. --max-ms <n> fails the run when the slowest median is over n, --max-launched-ms <n>
when a launch's median is (`--max-launched-ms 850` is what the app does on a quiet machine: before the launch path
was cut it took 920 to 1400).
"""
import argparse, asyncio, json, os, signal, socket, statistics, subprocess, threading, time, urllib.request
from datetime import datetime
import harness, simulator, wire

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TARGET = os.path.abspath(os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "target")))
BIN, RELAY = os.path.join(TARGET, "release", "airband"), os.path.join(TARGET, "release", "airband-relay")
APP = "dev.airband.app"
SIM_TYPE = os.environ.get("AIRBAND_E2E_SIMULATOR", "com.apple.CoreSimulator.SimDeviceType.iPhone-17")
DERIVED = os.environ.get("AIRBAND_E2E_DERIVED", os.path.join(TARGET, "reopen-e2e-derived"))
# what the simulator keeps lives in a disk image next to the build, not on the Mac's own disk (as tools/e2e-phone.py's)
SIMS_IMAGE = os.environ.get("AIRBAND_E2E_SIMS_REOPEN", os.path.join(TARGET, "reopen-e2e-sims.sparsebundle"))
DELAY = int(os.environ.get("AIRBAND_E2E_RELAY_DELAY_MS", "75")) / 1000
# an address on a private network that nothing answers at: a phone away from home is given his computer's like it
UNREACHABLE = "10.255.255.1"
# how long a request the app left open is taken to be alive (the core's DEAD_LINE is the tower's hold and a margin)
RETURN_AFTER = 40

ap = argparse.ArgumentParser()
ap.add_argument("--rounds", type=int, default=3, help="times each kind of opening is timed, for each way")
ap.add_argument("--ways", default="relay,near,unreachable", help="which ways to time, of relay, near and unreachable")
ap.add_argument("--kinds", default="resumed,launched", help="of resumed, returned and launched; in the simulator an app in the background that long is let run again by the system, so returned is drawn before it is brought forward")
ap.add_argument("--json", help="write the numbers here too")
ap.add_argument("--max-ms", type=float, help="fail when the slowest median is over this")
ap.add_argument("--max-launched-ms", type=float, help="fail when the median of a launch, any way, is over this")
ap.add_argument("--no-build", action="store_true", help="use the app built last time")
args = ap.parse_args()


def listening(port):
    with socket.socket() as s:
        return s.connect_ex(("127.0.0.1", port)) == 0


def until(fact, seconds):
    end = time.time() + seconds
    while not fact() and time.time() < end:
        time.sleep(0.05)
    return fact()


class Far:
    """A stand-in for the internet between the relay and everyone else: what passes, each way, arrives `delay`
    seconds after it was sent, in order."""

    def __init__(self, to_port, delay):
        self.to_port, self.delay, self.port = to_port, delay, wire.free_port()
        self.loop = asyncio.new_event_loop()
        threading.Thread(target=self.loop.run_forever, daemon=True).start()
        asyncio.run_coroutine_threadsafe(self.start(), self.loop).result(10)

    async def start(self):
        await asyncio.start_server(self.handle, "127.0.0.1", self.port)

    async def pump(self, reader, writer):
        queue = asyncio.Queue()

        async def later():
            while True:
                due, data = await queue.get()
                await asyncio.sleep(max(0, due - self.loop.time()))
                if data is None:
                    break
                writer.write(data)
                await writer.drain()
            writer.close()

        sending = asyncio.ensure_future(later())
        try:
            while True:
                data = await reader.read(65536)
                await queue.put((self.loop.time() + self.delay, data or None))
                if not data:
                    break
        except (ConnectionError, OSError):
            await queue.put((0, None))
        await sending

    async def handle(self, reader, writer):
        try:
            r2, w2 = await asyncio.open_connection("127.0.0.1", self.to_port)
        except OSError:
            writer.close()
            return
        await asyncio.gather(self.pump(reader, w2), self.pump(r2, writer), return_exceptions=True)


class Computer:
    """A relay behind the stand-in for the internet, and a tower in a folder of its own, reached as `way` says."""

    def __init__(self, suite, way):
        self.way = way
        self.dir = suite.folder(way)
        self.home, data, self.project = (os.path.join(self.dir, d) for d in ("tower", "relay", "shop"))
        for d in (os.path.join(self.home, ".airband"), data, self.project):
            os.makedirs(d)
        suite.on_end(self.stop)
        relay_port, self.port = wire.free_port(), wire.free_port()
        self.tower = None
        self.relay = subprocess.Popen([RELAY], env=dict(os.environ, PORT=str(relay_port), HOST="127.0.0.1", AIRBAND_RELAY_DATA=data), stdout=open(suite.log(f"{way}-relay"), "a"), stderr=subprocess.STDOUT)
        suite.must(f"{way}: the relay starts", until(lambda: listening(relay_port), 20))
        self.far = Far(relay_port, DELAY)
        json.dump({"port": self.port, "token": "own", "radio_token": "radio", "station": "Sim Desk", "relay": f"http://127.0.0.1:{self.far.port}",
                   "summarizer": {"kind": "none"}, "lan": way == "near", "permission_wait": 600}, open(os.path.join(self.home, ".airband", "config.json"), "w"))
        self.env = dict(os.environ, HOME=self.home, USERPROFILE=self.home, AIRBAND_STAND_IN_NO_PRIVATE_NETWORK="1")
        if way == "unreachable":
            self.env["AIRBAND_STAND_IN_UNREACHABLE"] = UNREACHABLE
        self.log = suite.log(f"{way}-tower")
        self.tower = subprocess.Popen([BIN, "run"], env=self.env, stdout=open(self.log, "a"), stderr=subprocess.STDOUT)
        suite.must(f"{way}: the tower starts", until(lambda: listening(self.port), 20))
        self.said = 0
        self.report("checkin")

    def report(self, *words):
        subprocess.run([BIN, "report", "--id", "a1", "--harness", "script", "--cwd", self.project, *words], env=self.env, check=True, capture_output=True, timeout=60)

    def pair(self):
        made = subprocess.run([BIN, "pair", "sim"], env=self.env, capture_output=True, text=True, check=True)
        link = [w for w in made.stdout.split() if w.startswith("airband:")][-1]
        channel = wire.keys_of(link)["channel"]

        def serving():
            # its own page says how it serves the pairing: through the relay, or here on its own network
            code, body = harness.ask("GET", f"http://127.0.0.1:{self.port}{wire.STATUS}", headers={"authorization": "Bearer own"}, timeout=10)
            paired = next((p for p in (body or {}).get("paired", []) if p.get("radio") == channel), None) if code == 200 and isinstance(body, dict) else None
            return ((paired or {}).get("link") or {}).get("state") in ("relay", "here")
        if not until(serving, 40):
            raise harness.Stop("the tower serves the new pairing")
        return link

    def newest(self):
        """The id of the newest message in the chat, as a radio of the computer's own reads it."""
        req = urllib.request.Request(f"http://127.0.0.1:{self.port}/v1/radio/feed?since=0", headers={"authorization": "Bearer radio", wire.SCHEMA_HEADER: wire.SCHEMA, "x-airband-radio": "timer",
                                     "x-airband-presence": json.dumps({"on_call": False, "showing_chat": False})})
        with urllib.request.urlopen(req, timeout=20) as r:
            return json.loads(r.read())["messages"][-1]["id"]

    def news(self, n=3):
        """The agent says `n` new things. The id of the last."""
        for _ in range(n):
            self.said += 1
            self.report("said", f"Step {self.said} is done.")
        return self.newest()

    def stop(self):
        for p in (self.tower, self.relay):
            if p is None or p.poll() is not None:
                continue
            p.terminate()
            try:
                p.wait(10)
            except subprocess.TimeoutExpired:
                p.kill()


class Log:
    """The app's timing lines, as the simulator logs them: each with when it was logged, by this Mac's clock."""

    def __init__(self, sim):
        self.lines, self.lock, self.pids = [], threading.Lock(), []
        self.proc = subprocess.Popen(["xcrun", "simctl", "spawn", sim, "log", "stream", "--style", "ndjson", "--level", "info", "--predicate", 'eventMessage CONTAINS "airband dev: timing"'],
                                     stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        threading.Thread(target=self.read, daemon=True).start()
        time.sleep(2)

    def read(self):
        for raw in self.proc.stdout:
            try:
                line = json.loads(raw)
            except ValueError:
                continue
            msg = line.get("eventMessage", "")
            if "airband dev: timing " not in msg:
                continue
            at = datetime.strptime(line["timestamp"], "%Y-%m-%d %H:%M:%S.%f%z").timestamp()
            with self.lock:
                self.lines.append((at, msg.split("airband dev: timing ", 1)[1]))
                self.pids.append(line.get("processID"))

    def since(self, t):
        with self.lock:
            return [(at, step) for at, step in self.lines if at >= t]

    def drawn(self, since, message, seconds=60):
        """When the message was first drawn after `since`: None when it was not within `seconds`."""
        found = []
        until(lambda: found.extend(at for at, step in self.since(since) if step == f"newest {message}") or bool(found), seconds)
        return found[0] if found else None

    def stop(self):
        self.proc.terminate()


def simctl(*a, check=True):
    return subprocess.run(["xcrun", "simctl", *a], capture_output=True, text=True, check=check)


# the app's process, as this Mac runs it: `simctl launch` says it ("dev.airband.app: 4242")
running = {"pid": None}


def launched(done):
    running["pid"] = int(done.stdout.strip().rsplit(":", 1)[-1])


def suspend(stop):
    """Suspend the app as iOS does a moment after it goes to the background (nothing of it runs; its connections stay
    as they were), or let it run again."""
    os.kill(running["pid"], signal.SIGSTOP if stop else signal.SIGCONT)


results = []
with harness.Suite("reopen") as s:
    if not args.no_build:
        print("Building the app for the simulator", flush=True)
        built = subprocess.run([os.path.join(ROOT, "scripts", "build-apple.sh")], env=dict(os.environ, CARGO_TARGET_DIR=TARGET), stdout=open(s.log("build"), "w"), stderr=subprocess.STDOUT)
        s.must("the app's core is built for the simulator", built.returncode == 0)
    runtime = simulator.newest_ios()
    s.must("this Mac has an iOS simulator runtime", runtime)
    # made only with room to spare on the Mac's disk, Spotlight off inside it, the disk watched while it runs, and
    # shut down and deleted however this ends (tools/simulator.py)
    phone = simulator.Simulator(s, SIM_TYPE, runtime["identifier"], name="airband-reopen", image=SIMS_IMAGE)
    sim = phone.udid
    phone.boot()
    for key in ("Assistant Enabled", "Dictation Enabled"):
        simctl("spawn", sim, "defaults", "write", "com.apple.assistant.support", key, "-bool", "false", check=False)
    if not args.no_build or not os.path.isdir(os.path.join(DERIVED, "Build")):
        b = subprocess.run(["xcodebuild", "build", "-project", os.path.join(ROOT, "apps", "apple", "Airband.xcodeproj"), "-scheme", "Airband", "-configuration", "Debug", "-destination", f"id={sim}",
                            "-derivedDataPath", DERIVED, f"AIRBAND_RUST_TARGET={TARGET}"], capture_output=True, text=True)
        with open(s.log("xcodebuild"), "w") as f:
            f.write(b.stdout + b.stderr)
        s.must("the app is built", b.returncode == 0)
    app = os.path.join(DERIVED, "Build", "Products", "Debug-iphonesimulator", "Airband.app")
    log = Log(sim)
    s.on_end(log.stop)
    print(f"Timing opening the app in a simulator of its own (iOS {runtime['version']}), the relay {int(DELAY * 1000)} ms away each way", flush=True)

    for way in args.ways.split(","):
        simctl("uninstall", sim, APP, check=False)
        simctl("install", sim, app)
        computer = Computer(s, way)
        link = computer.pair()
        launch = ["launch", sim, APP, "-airband.devLink", link, "-airband.devNoPush", "YES", "-airband.devTimings", "YES", "-airband.onboarded", "YES"]
        newest = computer.news(1)
        t = time.time()
        launched(simctl(*launch))
        s.must(f"{way}: the app draws the newest message after pairing", log.drawn(t, newest, 60) is not None)
        # once settled: its first answers in, the computer's addresses tried
        time.sleep(5)
        for kind in args.kinds.split(","):
            for n in range(args.rounds):
                if kind == "launched":
                    simctl("terminate", sim, APP)
                else:
                    # another app in front: this one goes to the background, and is suspended a moment later
                    simctl("launch", sim, "com.apple.Preferences")
                    # the system lets it run again while it takes it to the background, the first time slowly
                    time.sleep(3)
                    suspend(True)
                time.sleep(2)
                if kind != "launched":
                    suspend(True)
                said = time.time()
                newest = computer.news(3)
                if kind != "launched":
                    suspend(True)
                # kept stopped meanwhile: the simulator lets a stopped process run again after a while, iOS does not
                end = time.time() + (RETURN_AFTER if kind == "returned" else 2 if kind == "resumed" else 0)
                while time.time() < end:
                    if kind != "launched":
                        suspend(True)
                    time.sleep(0.25)
                t = time.time()
                if kind != "launched":
                    suspend(False)
                launched(simctl(*launch))
                # drawn before it was brought forward (it was not suspended after all) counts as less than nothing
                at = log.drawn(said, newest)
                steps = [(round((a - t) * 1000), st if not st.startswith("newest ") else "newest" + (" (this)" if st == f"newest {newest}" else "")) for a, st in log.since(t)]
                # when the system started the process, as the app read it: placed at that time, not at when it was logged
                steps = sorted((round(int(st.split()[1]) - t * 1000), "exec") if st.startswith("exec ") else (m, st) for m, st in steps)
                ms = None if at is None else round((at - t) * 1000)
                results.append({"way": way, "kind": kind, "round": n, "ms": ms, "steps": steps})
                if os.environ.get("AIRBAND_E2E_DEBUG"):
                    print("    pids", running["pid"], [(round((a - t) * 1000), st, pid) for (a, st), pid in zip(log.lines, log.pids) if a >= said])
                print(f"  {way:11} {kind:9} {'not drawn' if ms is None else f'{ms} ms':>10}   " + ", ".join(f"{st} {m}" for m, st in steps if m <= (ms or 60000)), flush=True)
                # back in front and settled before the next round
                time.sleep(3)
        simctl("terminate", sim, APP, check=False)
        computer.stop()

    print("\nMedian time to the newest message drawn (ms):")
    medians = {}
    for way in args.ways.split(","):
        row = []
        for kind in args.kinds.split(","):
            got = [r["ms"] for r in results if r["way"] == way and r["kind"] == kind]
            med = None if not got or None in got else statistics.median(got)
            medians[(way, kind)] = med
            row.append(f"{kind} {'—' if med is None else int(med)}" + (f" (of {', '.join('-' if g is None else str(g) for g in got)})" if got else ""))
        print(f"  {way:11} " + "   ".join(row))
    if args.json:
        json.dump(results, open(args.json, "w"), indent=1)
    worst = list(medians.values())
    s.check("every opening drew the newest message", None not in worst, [k for k, m in medians.items() if m is None])
    if args.max_ms is not None and None not in worst:
        s.check(f"the slowest median is at most {args.max_ms:.0f} ms", max(worst) <= args.max_ms, max(worst))
    if args.max_launched_ms is not None and None not in worst:
        over = {way: m for (way, kind), m in medians.items() if kind == "launched" and m > args.max_launched_ms}
        s.check(f"a launch's median is at most {args.max_launched_ms:.0f} ms", not over, over)
    s.check("the Mac's disk kept its floor", not phone.low.is_set())
