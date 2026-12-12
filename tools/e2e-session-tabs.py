"""Windows OpenCode 2 regression suite. Run with CARGO_TARGET_DIR pointing to a release build.
Uses a real hidden terminal, the native server and ACP, and an OpenAI-compatible model on loopback.
"""
import base64
import contextlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import threading
import time
import uuid
from http.server import BaseHTTPRequestHandler

import harness
from harness import BIN, Suite, Tower, ask, until
import wire


class Model(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["content-length"])))
        seen = self.server.marker in json.dumps(request)
        self.server.history.append(seen)
        self.server.answer.wait(20)
        text = self.server.marker if seen else "READY"
        choice = {"index": 0, "delta": {"role": "assistant", "content": text}, "finish_reason": None}
        chunk = {"id": "chatcmpl-fixture", "object": "chat.completion.chunk", "created": int(time.time()),
                 "model": "big-pickle", "choices": [choice]}
        first = json.dumps(chunk)
        chunk["choices"] = [{"index": 0, "delta": {}, "finish_reason": "stop"}]
        data = ("data: " + first + "\n\ndata: " + json.dumps(chunk) + "\n\ndata: [DONE]\n\n").encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def stop(process):
    if process.poll() is None:
        process.terminate()
        process.wait(timeout=15)


def exercise(suite, stack):
    project = Path(suite.folder("project"))
    tower = Tower(suite, projects={"scratch": str(project)}, lan=False, updates_off=True)
    home = Path(tower.home)
    for name in list(tower.env):
        if name.startswith(("OPENCODE_", "AIRBAND_")):
            tower.env.pop(name)
    for key, folder in {"XDG_STATE_HOME": "state", "XDG_CONFIG_HOME": "config",
                        "XDG_DATA_HOME": "data", "XDG_CACHE_HOME": "cache"}.items():
        tower.env[key] = str(home / folder)
    password = uuid.uuid4().hex
    tower.env.update(OPENCODE_SERVER_PASSWORD=password, PARITY_API_KEY="fixture")
    model = suite.serve(Model)
    model.marker = uuid.uuid4().hex
    model.history = []
    model.answer = threading.Event()
    model.answer.set()
    stack.callback(model.answer.set)

    config = home / "config" / "opencode"
    config.mkdir(parents=True)
    model_url = f"http://127.0.0.1:{model.server_port}/v1"
    provider = {"env": ["PARITY_API_KEY"], "package": "@opencode/ai/providers/openai-compatible",
                "settings": {"baseURL": model_url}, "models": {"big-pickle": {"name": "Test model"}}}
    (config / "opencode.json").write_text(json.dumps({"model": "opencode/big-pickle", "providers": {"opencode": provider}}))
    port = wire.free_port()
    url = f"http://127.0.0.1:{port}"
    log = stack.enter_context(open(suite.log("native"), "wb"))
    server = subprocess.Popen(["opencode", "serve", "--hostname", "127.0.0.1", "--port", str(port)],
                              cwd=project, env=tower.env, stdout=log, stderr=subprocess.STDOUT,
                              creationflags=subprocess.CREATE_NO_WINDOW)
    stack.callback(stop, server)
    auth = {"authorization": "Basic " + base64.b64encode(("opencode:" + password).encode()).decode()}

    def native(method, path, body=None):
        return ask(method, url + "/api/session" + path, body, auth, timeout=40)

    assert until(lambda: native("GET", "?limit=1")[0] == 200, 30), "native service did not start"
    state = home / "state" / "opencode"
    state.mkdir(parents=True, exist_ok=True)
    (state / "service.json").write_text(json.dumps({"url": url, "password": password, "pid": server.pid}))

    def create():
        status, session = native("POST", "", {})
        assert status == 200, session
        return session["data"]["id"]

    def terminal(session):
        startup = subprocess.STARTUPINFO()
        startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = 0
        process = subprocess.Popen(["opencode", "--server", url, "-s", session], cwd=project,
                                   env=tower.env, creationflags=subprocess.CREATE_NEW_CONSOLE, startupinfo=startup)
        stack.callback(stop, process)
        return process

    def screen(process):
        result = subprocess.run([BIN, "screen", "read", str(process.pid)], stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, timeout=8)
        return result.stdout.decode("utf-8", errors="replace")

    target, sibling = create(), create()
    title = "Session handoff " + uuid.uuid4().hex[:8]
    assert native("PATCH", "/" + target, {"title": title})[0] == 204
    assert native("POST", "/" + target + "/model", {"model": {"providerID": "opencode", "id": "big-pickle"}})[0] == 204
    assert native("POST", "/" + target + "/agent", {"agent": "build"})[0] == 204
    assert native("POST", "/" + target + "/prompt", {"text": "Reply READY."})[0] == 200
    original = terminal(target)
    assert until(lambda: title in screen(original), 45), "source terminal did not open"

    # An already-open terminal must pick up the plugin installed by the tower.
    installed = home / ".airband" / "bin" / "airband.exe"
    installed.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(BIN, installed)
    try:
        harness.BIN = str(installed)
        tower.start()
    finally:
        harness.BIN = BIN

    def row():
        return next((a for a in tower.roster() if a["id"] == target), {})

    def action(name):
        return tower.http("POST", wire.path(name), {"agent": target})

    def send(words):
        return tower.utter(words, to=[target])

    suite.must("an already-open terminal picks up the plugin", until(lambda: row().get("takes_over") and row().get("waiting"), 50))
    second = terminal(target)
    suite.must("two terminals showing one chat disable takeover", until(lambda: title in screen(second) and row().get("takes_over") is False, 45))
    suite.must("End refuses ambiguous tabs", action("End")[0] == 409)
    stop(second)
    suite.must("a stale terminal registration expires", until(lambda: row().get("takes_over"), 45))
    model.answer.clear()
    before = len(model.history)
    sender = threading.Thread(target=send, args=("Remember " + model.marker,))
    sender.start()
    try:
        assert until(lambda: len(model.history) > before and row().get("state") == "working", 18)
        suite.must("busy End is refused", action("End")[0] == 409)
        suite.must("busy takeover is refused", action("TakeOver")[0] == 409)
    finally:
        model.answer.set()
        sender.join(30)
    suite.must("live reply reaches original terminal", until(lambda: model.marker in screen(original) and row().get("waiting"), 45))
    assert action("TakeOver")[0] == 200
    assert until(lambda: row().get("held"), 90), row().get("taking_over")
    suite.must("original terminal releases just the selected tab", title not in screen(original))
    before = len(model.history)
    send("Recall the previous marker.")
    suite.must("held turn includes original history", until(lambda: any(model.history[before:]), 60))
    assert until(lambda: row().get("waiting"), 30)
    suite.must("held End succeeds", action("End")[0] == 200)
    stop(original)
    external = create()
    other_title = "End this chat " + uuid.uuid4().hex[:8]
    assert native("PATCH", "/" + external, {"title": other_title})[0] == 204
    other = terminal(external)
    suite.must("separate external chat opens", until(lambda: other_title in screen(other) and any(a["id"] == external for a in tower.roster()), 45))
    ended = tower.http("POST", wire.path("End"), {"agent": external})
    suite.must("direct End succeeds", ended[0] == 200, ended)
    suite.must("direct End archives the chat and closes its tab", until(lambda: native("GET", "/" + external)[1]["data"]["time"].get("archived") and other_title not in screen(other), 30))
    suite.must("ended holder stays off the live roster", all(a["id"] != target for a in tower.roster()))
    suite.must("sibling and server remain available", native("GET", "/" + sibling)[0] == 200 and server.poll() is None)



if __name__ == "__main__":
    if os.name != "nt" or not shutil.which("opencode"):
        raise SystemExit("This suite requires Windows and OpenCode 2.")
    with Suite("session-tabs") as suite, contextlib.ExitStack() as cleanup:
        exercise(suite, cleanup)
