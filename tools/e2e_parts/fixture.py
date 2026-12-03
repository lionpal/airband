"""What every section of tools/e2e.py speaks to the tower with: one tower in a throwaway home, the agents' stand-ins
(each a delivery command that keeps what it is handed), and his radios, each saying where it stands.

Everything is read as typed data: a reply's `effect` and other fields, the feed's messages by their agent's id
and the roster by its typed callsign parts, `/v1/status`. What an agent is handed is the one thing that is text
by nature (it is for a model to read); it is compared with the words the suite itself made.
"""
import json, os, sys
from http.server import BaseHTTPRequestHandler

import harness, wire
from harness import Stop, until

# his name, as the harness's tower settings give it: the line in front of his words to an agent says it
NAME = "Charles"
# What a stand-in agent is handed is kept in got/<agent>, each handing ended by this byte, so one is told from the
# next exactly.
END = "\x1e"


def model(args):
    """The model that reads everything: Claude Code as a command with his own login where it is (never copied), or
    with --gemini a Gemini key given in the environment (GEMINI_API_KEY), or with --local the model the tower
    fetches and runs itself (catalog/providers/qwen.json)."""
    if "--gemini" in args:
        m = {"kind": "gemini", "offer": "flash-lite", "key": os.environ["GEMINI_API_KEY"]}
        if os.environ.get("GEMINI_MODEL"):
            m["model"] = os.environ["GEMINI_MODEL"]
        return m
    if "--local" in args:
        return {"kind": "qwen", "offer": "qwen-4b"}
    return {"kind": "command", "offer": "own", "argv": ["env", f"HOME={os.path.expanduser('~')}", "claude", "-p", "--model", "haiku", "--no-session-persistence", "--strict-mcp-config",
                                                     "--setting-sources", "project", "--system-prompt", "You rewrite messages. Reply with the JSON asked for and nothing else.", "--tools", ""]}


class E:
    """The fixture: `s` the suite, `tower` its tower, `projects` the agents' folders, and what sections pass on."""

    def __init__(self, s, args):
        self.s, self.args = s, args
        self.run_id = os.urandom(4).hex()
        self.projects = s.folder("code")
        for p in ("catalog", "logistics", "orders", "payouts"):
            s.folder("code", p)
        self.got = s.folder("got")
        # Accounts are tried against made-up logins: two keychain items under names of this run's own, in a keychain
        # file of this run's own in its folder (never his login keychain), and a stand-in for the account service.
        self.live_item, self.vault_items = f"airband-e2e-live-{self.run_id}", f"airband-e2e-vault-{self.run_id}"
        self.keychain = os.path.join(s.work, "e2e.keychain-db")
        # the stand-in for the account service, on a port it binds itself before the tower is told it: what it
        # answers is the accounts section's (`stand_in`, its GET and POST), and nothing until then
        self.stand_in = None
        fixture = self

        class StandIn(BaseHTTPRequestHandler):
            def log_message(self, *a): pass

            def do_GET(self):
                (fixture.stand_in.GET if fixture.stand_in else lambda h: h.send_error(503))(self)

            def do_POST(self):
                (fixture.stand_in.POST if fixture.stand_in else lambda h: h.send_error(503))(self)
        at = f"http://127.0.0.1:{s.serve(StandIn).server_address[1]}"
        self.stand_in_env = {"AIRBAND_STAND_IN_ACCOUNTS": at, "AIRBAND_STAND_IN_TOKENS": f"{at}/token",
                             "AIRBAND_STAND_IN_LIVE_ITEM": self.live_item, "AIRBAND_STAND_IN_VAULT_ITEM": self.vault_items, "AIRBAND_STAND_IN_KEYCHAIN": self.keychain}
        self.tower = s.tower("tower", env=self.stand_in_env, permission_wait=25, summarizer=model(args),
                             launchers={"test": {"argv": ["sh", "-c", 'printf "%s\\n" "$@" > "{cwd}/launched.txt"', "sh", "{options}", "{task}"], "models": {"fable": "fable-id", "opus": "opus-id"},
                                                 "efforts": ["low", "medium", "high"], "with_model": ["--model", "{model}"], "with_effort": ["--effort", "{effort}"]}},
                             launcher="test", quick=[{"label": "Make no mistakes", "text": "Make no mistakes."}])
        self.tower.env.pop("CLAUDE_CONFIG_DIR", None)
        self.home = self.tower.home
        if "--local" in args and os.environ.get("AIRBAND_LOCAL_CACHE"):
            # a folder that already has the model, so it is not fetched again (2.7 GB)
            os.makedirs(os.path.join(self.home, ".airband", "local"))
            os.symlink(os.environ["AIRBAND_LOCAL_CACHE"], os.path.join(self.home, ".airband", "local", "models"))
        # Where each radio here says it stands, which every request of a radio's says: the one that types has the
        # chat in front of him; the ones that read aloud are on a call.
        self.stands = {"reader": {"on_call": True, "showing_chat": False}, "reader2": {"on_call": True, "showing_chat": False}}

    # speaking to the tower
    def http(self, method, path, body=None, token=None, radio="e2e", timeout=90):
        stands = self.stands.get(radio, {"on_call": False, "showing_chat": True})
        return self.tower.http(method, path, body, token=token, radio=radio, timeout=timeout, headers={wire.PRESENCE_HEADER: json.dumps(stands)})

    def own(self, method, path, body=None):
        """With the tower's own token: what an agent's harness and `airband status` use."""
        return self.tower.http(method, path, body, token=self.tower.own)

    def status(self):
        return self.tower.status() or {}

    def event(self, agent, event):
        """An agent's harness reports one event (`airband.agent/1`)."""
        return self.own("POST", wire.agent_path("Events"), {"schema": wire.AGENT_SCHEMA, "agent": agent, "event": event})

    def said(self, text, radio="e2e", **more):
        """He says something; what came of it (the reply), once it is answered. The tower takes it at once; asking
        again under the same id says where it stands, until it is answered. A refusal stops the section."""
        body = {"text": text, "id": os.urandom(6).hex(), **more}
        answer = {}

        def answered():
            code, took = self.http("POST", wire.path("Utterance"), body, radio=radio)
            if wire.refusal(took):
                raise Stop(f"the tower took what was said ({code}, refused as {wire.refusal(took)})")
            answer.update(took or {})
            return (took or {}).get("state") == "answered"
        if not until(answered, 120):
            raise Stop("what he said was answered")
        return answer["reply"]

    # the agents' stand-ins
    def folder(self, project):
        return os.path.join(self.projects, project)

    def report(self, agent, project, title, *words, harness_id="claude-code", deliver=True, timeout=60):
        """An agent's harness reports something, through the generic adapter. With `deliver`, what it is handed is
        kept for `handed`; without, the agent has no way in but its harness's own."""
        out = os.path.join(self.got, agent)
        more = ["--title", title] if title else []
        if deliver:
            more += ["--deliver-command", json.dumps(["sh", "-c", f"cat >> '{out}'; printf '{END}' >> '{out}'"])]
        return self.tower.run("report", "--id", agent, "--harness", harness_id, "--cwd", self.folder(project), *more, *words, timeout=timeout)

    def session(self, ident, project, event, title=None, record=None):
        """A Claude Code session's hook reports an event, with its transcript where the tower reads its steps."""
        agent = {"id": ident, "harness": "claude-code", "cwd": self.folder(project), "meta": {"transcript": record or self.transcript}}
        if title:
            agent["title"] = title
        return self.event(agent, event)

    def handed(self, agent):
        """Everything the agent was handed, in order, each as it came."""
        path = os.path.join(self.got, agent)
        if not os.path.exists(path):
            return []
        with open(path) as f:
            return [h for h in f.read().split(END) if h]

    def lines(self, handing):
        return [l for l in handing.strip().splitlines() if l.strip()]

    # the feed, read as data
    def feed(self, since=0, radio="e2e", query=""):
        return self.http("GET", f"{wire.path('Feed')}?since={since}{query}", radio=radio)[1] or {}

    @staticmethod
    def called(parts):
        """A callsign's typed parts as the text a screen shows it as."""
        return f"{parts['project']} {parts['number']}" if isinstance(parts, dict) else None

    def roster(self, f=None):
        """The roster by the text each callsign is shown as, each with its team's name (`group`)."""
        f = f if f is not None else self.feed()
        out = {}
        for a in f.get("roster", []):
            parts = a["callsign"]
            if isinstance(parts, dict):
                a = {**a, "parts": parts, "group": parts["project"]}
                out[self.called(parts)] = a
        return out

    def agent(self, ident, f=None):
        """The roster's entry for this agent, by its id."""
        return next((a for a in self.roster(f).values() if a["id"] == ident), {})

    def by(self, agent, f=None, newest=True):
        """The newest (or first) message an agent said, by its id."""
        hits = [m for m in (f if f is not None else self.feed())["messages"] if m.get("agent") == agent and not m.get("his")]
        return (hits[-1] if newest else hits[0]) if hits else None

    def his(self, text, f=None):
        """His messages that are these words, exactly."""
        return [m for m in (f if f is not None else self.feed())["messages"] if m.get("his") and m["text"] == text]

    def card(self, agent=None, after=(), permission=True, seconds=10, radio="e2e"):
        """The newest open card (a request for leave, or a question its tool put) of this agent's, or of any when
        none is named, that is not one of `after`; None when none comes in time."""
        def found():
            hits = [m for m in self.feed(radio=radio)["messages"] if m.get("open") and bool(m.get("permission")) == permission and m["id"] not in after
                    and (agent is None or m.get("agent") == agent) and m.get("options")]
            return hits[-1] if hits else None
        return until(found, seconds, 0.25)

    def message(self, ident):
        return next((m for m in self.feed()["messages"] if m["id"] == ident), None)

    def cards(self):
        return {m["id"] for m in self.feed()["messages"] if m.get("options") or m.get("permission")}


def sent_to(reply):
    """The agents a reply says his words went to, by their ids; None when it was not sent."""
    effect = (reply or {}).get("effect") or {}
    return sorted(effect.get("to", [])) if effect.get("effect") == "sent" else None


def effect(reply):
    return ((reply or {}).get("effect") or {}).get("effect")


def launching(reply):
    """What a reply says is being started: (team, model id, effort id); None when nothing is."""
    e = (reply or {}).get("effect") or {}
    return (e.get("team"), e.get("model"), e.get("effort")) if e.get("effect") == "launching" else None


def on_mac():
    return sys.platform == "darwin"
