"""Claude Code, as the suites stand in for it: its records in the shapes its adapter's fixtures captured, and
his own login copied for a run only when it will not need refreshing before the run is over."""
import json, os, subprocess, time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


class ClaudeCodeShapes:
    """Claude Code's own records, in the shapes its adapter's fixtures captured from real sessions
    (crates/airband-cli/src/adapters/tools/claude_code/fixtures): a suite takes one and changes only what it is
    about, so no suite hand-types a hook payload or a transcript line."""

    FIXTURES = os.path.join(ROOT, "crates", "airband-cli", "src", "adapters", "tools", "claude_code", "fixtures")

    def __init__(self):
        with open(os.path.join(self.FIXTURES, "hooks.json")) as f:
            self._hooks = [e["hook"] for e in json.load(f) if "hook" in e]
        with open(os.path.join(self.FIXTURES, "transcript.jsonl")) as f:
            self._records = [json.loads(line) for line in f if line.strip()]

    def hook(self, event, tool=None, **over):
        """A hook payload of this event (and tool), as Claude Code sends it, with `over` in place of its fields."""
        found = next(h for h in self._hooks if h.get("hook_event_name") == event and (tool is None or h.get("tool_name") == tool))
        return {**json.loads(json.dumps(found)), **over}

    def record(self, kind, **over):
        """A transcript line of this `type`, as Claude Code writes it, with `over` in place of its fields."""
        found = next(r for r in self._records if r.get("type") == kind)
        return {**json.loads(json.dumps(found)), **over}


# A copied login must not need refreshing before the run is over: a copy that refreshes itself changes the refresh
# token it shares with his own, which signs his own out.
LONGEST_RUN = 3600


def lasts(expires_at_seconds, refreshed_at_seconds=None):
    """Whether a login can be used as it is, for longer than any run: its access token is good past the run, and
    (Codex) it is not old enough for its tool to refresh it on its own (eight days)."""
    now = time.time()
    fresh = refreshed_at_seconds is None or now - refreshed_at_seconds < 7 * 86400
    return expires_at_seconds is not None and expires_at_seconds > now + LONGEST_RUN and fresh


class Login:
    """What came of copying his Claude Code login for a suite's own settings folder."""
    COPIED, NONE, WOULD_REFRESH = "copied", "none", "would_refresh"


def copy_claude_login(suite, config_dir):
    """His Claude Code login, copied from this Mac's keychain to `.credentials.json` in a settings folder of the
    suite's own (the file Claude Code reads where it has no keychain item of its own), only when it `lasts`; the
    copy is deleted when the suite ends, whatever happened. Never printed. A `Login` value."""
    path = os.path.join(config_dir, ".credentials.json")
    suite.on_end(lambda: os.path.exists(path) and os.remove(path))
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "w") as f:
        found = subprocess.run(["security", "find-generic-password", "-s", "Claude Code-credentials", "-w"], stdout=f, stderr=subprocess.DEVNULL).returncode == 0
    if not found:
        os.remove(path)
        return Login.NONE
    try:
        with open(path) as f:
            expires = json.load(f)["claudeAiOauth"]["expiresAt"] / 1000
    except (ValueError, KeyError, TypeError):
        expires = None
    if not lasts(expires):
        os.remove(path)
        return Login.WOULD_REFRESH
    return Login.COPIED
