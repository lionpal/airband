"""Exercise external Codex threads through the radio against the installed native Codex server.
Uses the local model below. Requires websocket-client; E2E_CODEX_EXE may name the native binary.
"""
import contextlib
import ctypes
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import threading
import time
import uuid
from http.server import BaseHTTPRequestHandler

import websocket
from harness import Suite, Tower, until
import wire


class Model(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        remembered = self.server.marker in json.dumps(body)
        self.server.history.append(remembered)
        self.server.answer.wait(20)
        text = self.server.marker if remembered else "READY"
        response = {"id": "resp_" + uuid.uuid4().hex, "object": "response", "model": "gpt-5.5",
                    "status": "completed", "output": []}
        item = {"id": "msg_" + uuid.uuid4().hex, "type": "message", "role": "assistant", "status": "completed",
                "content": [{"type": "output_text", "text": text, "annotations": []}]}
        events = [
            {"type": "response.created", "response": dict(response, status="in_progress")},
            {"type": "response.output_item.added", "output_index": 0, "item": dict(item, content=[], status="in_progress")},
            {"type": "response.output_text.delta", "output_index": 0, "content_index": 0, "item_id": item["id"], "delta": text},
            {"type": "response.output_item.done", "output_index": 0, "item": item},
            {"type": "response.completed", "response": dict(response, output=[item])},
        ]
        data = "".join("data: " + json.dumps(event) + "\n\n" for event in events).encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def connect(path):
    # Python on Windows does not expose the AF_UNIX sockaddr that the native app server uses.
    if hasattr(socket, "AF_UNIX"):
        stream = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        try:
            stream.connect(str(path))
        except OSError:
            stream.close()
            raise
    else:
        stream = socket.socket(1, socket.SOCK_STREAM)
        address = struct.pack("H", 1) + os.fsencode(path) + b"\0"
        if ctypes.windll.ws2_32.connect(ctypes.c_size_t(stream.fileno()), address, len(address)):
            stream.close()
            raise OSError("The native socket is not ready")
    return websocket.create_connection("ws://localhost/", socket=stream, timeout=10)


class Native:
    def __init__(self, path):
        self.socket = connect(path)
        self.sequence = 0
        self.call("initialize", {"clientInfo": {"name": "session-test", "version": "1"}})
        self.socket.send(json.dumps({"method": "initialized"}))

    def call(self, method, params):
        self.sequence += 1
        self.socket.send(json.dumps({"id": self.sequence, "method": method, "params": params}))
        while True:
            reply = json.loads(self.socket.recv())
            if reply.get("id") == self.sequence:
                if "error" in reply:
                    raise RuntimeError(f"{method}: {reply['error']}")
                return reply["result"]


def exercise(suite, stack):
    program = os.getenv("E2E_CODEX_EXE") or shutil.which("codex.exe" if os.name == "nt" else "codex")
    if not program and os.name == "nt" and shutil.which("codex.cmd"):
        vendor = Path(shutil.which("codex.cmd")).parent.parent / "@openai"
        program = next(vendor.glob("codex-win32-*/vendor/*/bin/codex.exe"), None)
    if not program:
        raise RuntimeError("Set E2E_CODEX_EXE to the installed Codex binary")
    project = suite.folder("project")
    tower = Tower(suite, "t", projects={"scratch": project}, lan=False, updates_off=True)
    for key in list(tower.env):
        if key.startswith(("AIRBAND_", "CODEX_")):
            tower.env.pop(key)
    home = Path(tower.home) / ".codex"
    control = home / "app-server-control"
    control.mkdir(parents=True, mode=0o777 if os.name == "nt" else 0o700)
    if os.name == "nt":
        subprocess.run(["icacls", str(control), "/inheritance:r", "/grant:r", os.environ["USERNAME"] + ":(OI)(CI)F"],
                       check=True, stdout=subprocess.DEVNULL)
    model = suite.serve(Model)
    model.marker, model.history, model.answer = uuid.uuid4().hex, [], threading.Event()
    model.answer.set()
    stack.callback(model.answer.set)
    (home / "config.toml").write_text(f'model="gpt-5.5"\nmodel_provider="fixture"\n[model_providers.fixture]\n'
                                      f'name="Fixture"\nwire_api="responses"\nbase_url="http://127.0.0.1:{model.server_port}/v1"\n')
    (home / "auth.json").write_text(json.dumps({"OPENAI_API_KEY": "fixture"}))
    tower.env.update(CODEX_HOME=str(home), CODEX_EXECUTABLE=str(program), OPENAI_API_KEY="fixture",
                     PATH=str(Path(program).parent) + os.pathsep + tower.env["PATH"])
    path = control / "app-server-control.sock"
    log = stack.enter_context(open(suite.log("codex-server"), "wb"))
    server = subprocess.Popen([program, "app-server", "--listen", "unix://" + str(path)], env=tower.env,
                              cwd=project, stdout=log, stderr=subprocess.STDOUT)
    stack.callback(lambda: (server.terminate(), server.wait(timeout=10)) if server.poll() is None else None)

    def ready():
        try:
            return Native(path)
        except OSError:
            return None

    native = until(ready, 30)
    suite.must("native server accepts connections", native)
    stack.callback(native.socket.close)
    tower.start()

    def persisted(session):
        try:
            thread = native.call("thread/read", {"threadId": session})["thread"]
            return thread["status"]["type"] == "idle" and "READY" in Path(thread["path"]).read_text(encoding="utf8")
        except (OSError, TypeError, RuntimeError):
            return False

    def create():
        thread = native.call("thread/start", {"cwd": project, "model": "gpt-5.5", "approvalPolicy": "on-request", "sandbox": "read-only"})
        session = thread["thread"]["id"]
        native.call("turn/start", {"threadId": session, "input": [{"type": "text", "text": "Say READY.", "text_elements": []}]})
        assert until(lambda: persisted(session), 30)
        return session

    target, sibling = create(), create()
    def row():
        return next((a for a in tower.roster() if a["id"] == target), {})

    def action(name, session=target):
        return tower.http("POST", wire.path(name), {"agent": session})

    suite.must("both existing threads discovered", until(lambda: row().get("takes_over") and len(tower.roster()) >= 2, 55))
    before = len(model.history)
    model.answer.clear()
    sender = threading.Thread(target=tower.utter, args=("Remember " + model.marker,), kwargs={"to": [target]})
    sender.start()
    try:
        suite.must("original thread receives the radio message", until(lambda: any(model.history[before:]) and row().get("state") == "working", 18))
        suite.must("busy End is refused", action("End")[0] == 409)
        suite.must("busy Take over is refused", action("TakeOver")[0] == 409)
    finally:
        model.answer.set()
        sender.join(30)
    suite.must("original turn finishes", until(lambda: row().get("waiting"), 40))
    suite.must("radio starts takeover", action("TakeOver")[0] == 200)
    suite.must("same native thread becomes held", until(lambda: row().get("held"), 100), row())
    suite.must("sibling thread remains loaded", sibling in native.call("thread/loaded/list", {})["data"])
    before = len(model.history)
    tower.utter("Recall the marker from the original conversation.", to=[target])
    suite.must("held turn includes original history", until(lambda: any(model.history[before:]), 60))
    suite.must("held End succeeds", action("End")[0] == 200)
    suite.must("external End archives only the sibling", action("End", sibling)[0] == 200 and sibling not in native.call("thread/loaded/list", {})["data"])
    suite.must("native server remains available", server.poll() is None)


if __name__ == "__main__":
    with Suite("cx") as suite, contextlib.ExitStack() as cleanup:
        exercise(suite, cleanup)
