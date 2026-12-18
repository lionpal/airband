"""What every end-to-end suite is made of, written once: its checks and their summary, a throwaway home that is
removed at the end, a tower and a relay of this build started on ports of their own, a radio speaking to the
tower (straight or sealed), and waiting on a fact instead of for a while.

    from harness import Suite, until
    with Suite("relay") as s:              # a throwaway folder, removed at the end; the checks' summary then too
        tower = s.tower(relay=relay.base)
        s.check("it answers", tower.status() is not None)

Every suite reads the tower's state through `/v1/status` and the radio routes, as typed data: never its log,
and never the words it says to him. The log is kept in the throwaway folder, and printed when the suite fails.
"""
import importlib.util, json, os, shutil, signal, subprocess, sys, tempfile, threading, time, traceback, urllib.error, urllib.request
from http.server import ThreadingHTTPServer

import wire

# What a suite prints (its checks, and a tower's or an agent's log when one fails) is UTF-8, and Windows' console
# and a pipe there take only its own code page: a log with a character outside it stopped the suite with a
# UnicodeEncodeError. So it is written as UTF-8, and anything that still cannot be is replaced, never fatal. The
# Python programs a suite starts (stand-ins, and those the tower starts) run in UTF-8 mode too, as tools/suites.py
# runs each suite.
for _stream in (sys.stdout, sys.stderr):
    _stream.reconfigure(encoding="utf-8", errors="replace")
os.environ["PYTHONUTF8"] = "1"

ROOT = wire.ROOT
BIN, RELAY_BIN = wire.BIN, wire.RELAY_BIN


def need_requirements():
    """Stop the suite unless every Python package tools/requirements.txt lists can be imported."""
    with open(os.path.join(ROOT, "tools", "requirements.txt")) as f:
        wanted = [line.split("#")[0].split("=")[0].split(">")[0].strip() for line in f]
    missing = [w for w in wanted if w and importlib.util.find_spec(w) is None]
    if missing:
        sys.exit(f"These suites need {', '.join(missing)}:  python3 -m pip install -r tools/requirements.txt")


need_requirements()


def until(fact, seconds=15, every=0.1):
    """Wait for `fact()` to be true, up to `seconds`; what it last was. Never a fixed wait: the moment it holds,
    the suite goes on."""
    end = time.monotonic() + seconds
    while True:
        got = fact()
        if got or time.monotonic() >= end:
            return got
        time.sleep(every)


def steady(fact, seconds):
    """`fact()` stays true for all of `seconds`: for checking that something does not happen (nothing more is
    sent, nothing is shown), which no event can say. True when it held throughout."""
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if not fact():
            return False
        time.sleep(0.1)
    return bool(fact())


class Stop(Exception):
    """A check the rest of a section stands on failed: the section stops there, and nothing after it is read
    from what the failed one did not give."""


class Suite:
    """One suite's run: its checks, its throwaway folder, and everything it started, all ended in `finally`.

    `with Suite(name) as s:` gives the suite; on leaving, whatever was started is stopped, the folder removed,
    and the checks' summary printed, with the exit code saying whether every one passed. A suite that stops on an
    error counts as failed, and says where it stopped."""

    def __init__(self, name, keep=False):
        self.name = name
        self.results = []
        self.skipped = []
        self.work = tempfile.mkdtemp(prefix=f"airband-{name}-")
        self.keep = keep or bool(os.environ.get("AIRBAND_E2E_KEEP"))
        self._ends = []
        self._logs = []

    # checks
    def check(self, name, ok, detail=""):
        self.results.append((name, bool(ok)))
        print(("  ok    " if ok else "  FAIL  ") + name + (f"   [{detail}]" if detail and not ok else ""), flush=True)
        return bool(ok)

    def judged(self, name, first, again, of=3, need=2):
        """A check on what a model made: it passes when `need` of up to `of` tries pass, and fails once that can no
        longer be. `first` is the try the suite already made, as (ok, detail); `again()` makes another and returns
        the same. A model that words or weighs one message otherwise now and then fails a run by itself; a change
        that makes it wrong most of the time still fails. Each try is said."""
        tries = [first]
        while sum(ok for ok, _ in tries) < need and len(tries) - sum(ok for ok, _ in tries) <= of - need:
            tries.append(again())
        passed = sum(ok for ok, _ in tries)
        return self.check(f"{name} [{passed} of {len(tries)}]", passed >= need, [d for ok, d in tries if not ok])

    def must(self, name, ok, detail=""):
        """A check the rest of the section stands on: when it fails, the section stops (`Stop`)."""
        if not self.check(name, ok, detail):
            raise Stop(name)
        return ok

    def skip(self, names, why):
        for name in [names] if isinstance(names, str) else names:
            self.skipped.append(name)
            print(f"  skip  {name}   [{why}]", flush=True)

    def section(self, title):
        """A heading, and a block that stops at its first failed `must` without stopping the suite."""
        return _Section(self, title)

    # what is started, ended at the end
    def on_end(self, end):
        self._ends.append(end)
        return end

    def folder(self, *parts):
        path = os.path.join(self.work, *parts)
        os.makedirs(path, exist_ok=True)
        return path

    def log(self, name):
        path = os.path.join(self.work, f"{name}.log")
        self._logs.append(path)
        return path

    def tower(self, name="tower", **settings):
        t = Tower(self, name, **settings)
        return t

    def relay(self, name="relay", **env):
        return Relay(self, name, **env)

    def serve(self, handler):
        """An HTTP server of the suite's own (a stand-in relay, push service or agent), on a port it binds itself."""
        server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        server.daemon_threads = True
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.on_end(lambda: (server.shutdown(), server.server_close()))
        return server

    def __enter__(self):
        signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
        return self

    def __exit__(self, kind, error, tb):
        if kind is not None and kind is not SystemExit:
            if kind is Stop:
                print(f"  the suite stopped: \"{error}\" failed, and the rest stands on it", flush=True)
            else:
                traceback.print_exception(kind, error, tb)
                self.results.append((f"the suite ran to its end ({kind.__name__})", False))
        for end in reversed(self._ends):
            try:
                end()
            except Exception as e:  # one that will not end never keeps the others from ending
                print(f"  (could not end something it started: {type(e).__name__})", flush=True)
        failed = [n for n, ok in self.results if not ok]
        if failed:
            for path in self._logs:
                if os.path.exists(path):
                    print(f"--- the end of {os.path.basename(path)}", flush=True)
                    with open(path, encoding="utf-8", errors="replace") as f:
                        print(f.read()[-3000:], flush=True)
        if self.keep:
            print(f"kept: {self.work}")
        else:
            shutil.rmtree(self.work, ignore_errors=True)
        print(f"\n{self.name}: {len(self.results) - len(failed)}/{len(self.results)} passed" + (f", {len(self.skipped)} skipped" if self.skipped else "")
              + ("" if not failed else "\nFailed:\n" + "\n".join(f"  {n}" for n in failed)), flush=True)
        code = 1 if failed or (kind is not None and kind is not SystemExit) else (error.code if kind is SystemExit else 0)
        sys.exit(code)


class _Section:
    def __init__(self, suite, title):
        self.suite = suite
        print(title, flush=True)

    def __enter__(self):
        return self.suite

    def __exit__(self, kind, error, tb):
        if kind is Stop:
            print(f"  the rest of this part stands on \"{error}\", so it is not tried", flush=True)
            return True
        return False


def ask(method, url, body=None, headers=None, timeout=30):
    """One HTTP request: (status, JSON body or raw bytes or None). 0 when nothing answered."""
    data = body if isinstance(body, (bytes, type(None))) else json.dumps(body).encode()
    req = urllib.request.Request(url, method=method, data=data, headers={"content-type": "application/json", **(headers or {})})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return r.status, _body(r.read())
    except urllib.error.HTTPError as e:
        return e.code, _body(e.read())
    except (urllib.error.URLError, OSError):
        return 0, None


def _body(raw):
    if not raw:
        return None
    try:
        return json.loads(raw)
    except ValueError:
        return raw


class Tower:
    """A tower of this build in a throwaway home: `settings` are its config.json's (the port, tokens and a
    summarizer of none are filled in). `start()` waits until it answers `/v1/status`; one whose port another took
    before it bound it is started again on another."""

    def __init__(self, suite, name="tower", env=None, **settings):
        self.suite, self.name = suite, name
        self.home = suite.folder(name)
        os.makedirs(os.path.join(self.home, ".airband"), exist_ok=True)
        self.own, self.radio_token = f"{name}-own", f"{name}-radio"
        self.settings = {"token": self.own, "radio_token": self.radio_token, "station": "e2e", "relay": None, "summarizer": {"kind": "none"}, "lan": False, **settings}
        # never on his private network: a test tower is served at 127.0.0.1 alone, unless a suite asks otherwise
        # (a build with the stand-ins reads this; `lan` is off above)
        # a coding tool's moved folder from his shell would lead out of the throwaway home to his own settings
        # (where the tower puts airband's MCP server, `adapters/mcp_servers.rs`): never passed on
        moved = {"CLAUDE_CONFIG_DIR", "CODEX_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "CLAUDE_SECURESTORAGE_CONFIG_DIR"}
        # A suite started by an agent must never act as that agent in the test tower.
        moved.update({"AIRBAND_HELD", "AIRBAND_HELD_ID", "AIRBAND_AGENT_ID", "AIRBAND_NAME", "AIRBAND_INTERNAL"})
        self.env = {**{k: v for k, v in os.environ.items() if k not in moved}, "HOME": self.home, "USERPROFILE": self.home, "AIRBAND_STAND_IN_NO_PRIVATE_NETWORK": "1", **(env or {})}
        self.logfile = suite.log(name)
        self.proc = None
        suite.on_end(self.stop)

    @property
    def config_path(self):
        return os.path.join(self.home, ".airband", "config.json")

    def config(self):
        with open(self.config_path) as f:
            return json.load(f)

    def write_config(self, **more):
        cfg = {**(self.config() if os.path.exists(self.config_path) else self.settings), **more}
        with open(self.config_path, "w") as f:
            json.dump(cfg, f)

    @property
    def port(self):
        return self.config()["port"]

    @property
    def base(self):
        return f"http://127.0.0.1:{self.port}"

    def start(self, answers=True):
        """Start it; with `answers`, wait until it answers (and stop the suite when it never does)."""
        for _ in range(3):
            if not os.path.exists(self.config_path) or "port" not in self.config():
                self.write_config(port=wire.free_port())
            self.proc = subprocess.Popen([BIN, "run"], env=self.env, stdout=open(self.logfile, "a"), stderr=subprocess.STDOUT)
            if not answers:
                return self
            if until(lambda: self.status() is not None or self.proc.poll() is not None, 20) and self.proc.poll() is None:
                return self
            if self.proc.poll() is None:
                break
            # ended before it answered: most often its port was taken in the meantime
            self.write_config(port=wire.free_port())
        raise Stop(f"{self.name} starts and answers")

    def stop(self):
        if self.proc and self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()

    def restart(self):
        self.stop()
        return self.start()

    def run(self, *args, timeout=60, env=None, input=None):
        """`airband <args>` in this tower's home."""
        return subprocess.run([BIN, *args], env={**self.env, **(env or {})}, capture_output=True, text=True, timeout=timeout, input=input)

    def triage(self, message, asked=None):
        """What this tower's model makes of one agent's message, asked the way the tower asks when one comes in
        (`airband triage --json`): `kind`, `say`, `options`, `recommended`, `read`, `cut`, `own_session`. None when
        no model answered."""
        r = self.run("triage", "--json", input=json.dumps({"message": message, "asked": asked}), timeout=180)
        try:
            return json.loads(r.stdout)
        except json.JSONDecodeError:
            return None

    # speaking to it
    def http(self, method, path, body=None, token=None, radio="e2e", showing=True, timeout=30, headers=None):
        """A radio's request (with the radio token, or `token`), with the schema and presence every radio sends."""
        h = {"authorization": f"Bearer {token or self.radio_token}", wire.SCHEMA_HEADER: wire.SCHEMA, wire.RADIO_HEADER: radio,
             wire.PRESENCE_HEADER: json.dumps({"on_call": False, "showing_chat": showing}), **(headers or {})}
        return ask(method, self.base + path, body, h, timeout)

    def status(self):
        """Its own page (`/v1/status`), or None when it does not answer."""
        code, body = ask("GET", self.base + wire.STATUS, headers={"authorization": f"Bearer {self.own}"}, timeout=10)
        return body if code == 200 and isinstance(body, dict) else None

    def paired(self, channel):
        """What its page says of the pairing with this channel."""
        return next((p for p in (self.status() or {}).get("paired", []) if p.get("radio") == channel), None)

    def link(self, channel):
        """How it serves that pairing now (`relay`, `here`, `refused`, `closed`, `trying`), or None."""
        return ((self.paired(channel) or {}).get("link") or {}).get("state")

    def leave(self, line):
        """The request for leave the chat's line `line` puts to him, as its page has it: `what` it asked to do (the
        tool's own words for it), the `agent`, and how it `ended` (`allowed`, `refused`, `at-keyboard`,
        `settled-there`, `ran-out`, `refused-by-tool`), or None."""
        return next((r for r in (self.status() or {}).get("leave", []) if r.get("line") == line), None)

    def feed(self, since=0, radio="e2e"):
        return self.http("GET", f"{wire.path('Feed')}?since={since}", radio=radio)[1] or {}

    def messages(self, radio="e2e"):
        return self.feed(radio=radio).get("messages", [])

    def roster(self, radio="e2e"):
        return self.feed(radio=radio).get("roster", [])

    def utter(self, text, radio="e2e", seconds=60, **more):
        """He says something: the reply, once it is answered (a dict: `say`, `effect`, ...), or None."""
        body = {"text": text, "id": os.urandom(6).hex(), **more}
        took = until(lambda: (lambda t: t if (t or {}).get("state") == "answered" else None)(self.http("POST", wire.path("Utterance"), body, radio=radio)[1]), seconds, 0.1)
        return (took or {}).get("reply")

    def report(self, agent, cwd, *words, deliver=None, timeout=30):
        """An agent saying something, as its tool's hook says it (`airband report`). With `deliver`, what it is
        sent is written to that file."""
        more = ["--deliver-command", json.dumps(["sh", "-c", f"cat >> '{deliver}'; echo >> '{deliver}'"])] if deliver else []
        return self.run("report", "--id", agent, "--harness", "script", "--cwd", cwd, *more, *words, timeout=timeout)


class Relay:
    """The relay of this build, keeping what it keeps in a throwaway folder; `env` adds to its environment."""

    def __init__(self, suite, name="relay", **env):
        self.suite, self.name = suite, name
        self.data = suite.folder(name)
        self.logfile = suite.log(name)
        self.env = env
        self.port = None
        self.proc = None
        suite.on_end(self.stop)

    @property
    def base(self):
        return f"http://127.0.0.1:{self.port}"

    def healthy(self):
        return ask("GET", self.base + "/healthz", timeout=2)[0] == 200

    def start(self):
        for _ in range(3):
            self.port = self.port or wire.free_port()
            env = dict(os.environ, PORT=str(self.port), HOST="127.0.0.1", AIRBAND_RELAY_DATA=self.data, **self.env)
            self.proc = subprocess.Popen([RELAY_BIN], env=env, stdout=open(self.logfile, "a"), stderr=subprocess.STDOUT)
            if until(lambda: self.healthy() or self.proc.poll() is not None, 20) and self.proc.poll() is None:
                return self
            if self.proc.poll() is None:
                break
            self.port = None
        raise Stop(f"{self.name} starts and answers")

    def stop(self):
        if self.proc and self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()


class Radio:
    """A paired radio speaking sealed (`wire.Pairing`): straight to a tower's sealed route, as a phone on his own
    network does, or through a relay's call route."""

    def __init__(self, pairing, base, through_relay=False):
        self.pairing, self.base, self.through_relay = pairing, base, through_relay

    def http(self, method, path, body=None, showing=True, on_call=False, timeout=40):
        call = {"t": int(time.time() * 1000), "id": os.urandom(8).hex(), "method": method, "path": path, "body": body if body is not None else {},
                "schema": wire.SCHEMA, "presence": {"on_call": on_call, "showing_chat": showing}}
        sealed = self.pairing.seal("to_tower", json.dumps(call).encode())
        where = wire.relay_path("call", self.pairing.channel) if self.through_relay else wire.RELAY["sealed"].replace("{channel}", self.pairing.channel)
        headers = {"content-type": "application/octet-stream"}
        if self.through_relay:
            headers["authorization"] = f"Bearer {self.pairing.radio_token}"
        code, raw = ask("POST", self.base + where, sealed, headers, timeout)
        if code != 200 or not isinstance(raw, bytes):
            return code, raw
        answer = json.loads(self.pairing.open("to_radio", raw))
        return answer["status"], answer.get("body")


# Claude Code's own shapes and his guarded login live with the other stand-ins; suites import them from here too.
from stand_ins.claude_code import LONGEST_RUN, ClaudeCodeShapes, Login, copy_claude_login, lasts  # noqa: E402,F401
