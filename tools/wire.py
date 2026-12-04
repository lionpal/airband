"""What every suite needs to speak to a tower as a radio of this build, and to seal and open what a pairing
carries: the protocols' schemas, headers, routes and key labels, read from the build itself (`airband wire`,
crates/airband-core/src/facts.rs), so no suite carries a copy of any of them.
"""
import hashlib, hmac, json, os, socket, subprocess, sys, urllib.parse

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BUILT = os.path.join(os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "target")), "release")
# a program's file name on Windows ends in .exe
EXE = ".exe" if os.name == "nt" else ""
BIN, RELAY_BIN = os.path.join(BUILT, "airband" + EXE), os.path.join(BUILT, "airband-relay" + EXE)
# Where the phone's core is built with the stand-ins in it (scripts/build-apple.sh with AIRBAND_STAND_INS): a target
# folder named stand-ins, the only kind that script builds them into. The build the suites run when it is one (as
# scripts/check.sh makes it), else one of that name inside it: however a suite is started, no link is needed.
_TARGET = os.path.abspath(os.path.dirname(BUILT))
APPLE_STAND_INS = _TARGET if os.path.basename(os.path.normpath(_TARGET)) == "stand-ins" else os.path.join(_TARGET, "stand-ins")
BUILD = ("    CARGO_TARGET_DIR=target/stand-ins cargo build --release -p airband-cli -p airband-relay --features airband-cli/stand-ins\n"
         "and run the suite with the same CARGO_TARGET_DIR.")


def _facts():
    if not os.path.isfile(BIN):
        sys.exit(f"{BIN} is not built. Build it with the stand-ins:\n{BUILD}")
    said = subprocess.run([BIN, "wire"], capture_output=True, text=True)
    try:
        return json.loads(said.stdout) if said.returncode == 0 else sys.exit(f"{BIN} does not say its protocols (it has no `airband wire`). Build it again:\n{BUILD}")
    except ValueError:
        sys.exit(f"{BIN} said its protocols in something other than JSON. Build it again:\n{BUILD}")


FACTS = _facts()
SCHEMA = FACTS["radio"]["schema"]
SCHEMA_HEADER = FACTS["radio"]["headers"]["schema"]
RADIO_HEADER = FACTS["radio"]["headers"]["radio"]
PRESENCE_HEADER = FACTS["radio"]["headers"]["presence"]
AGENT_SCHEMA = FACTS["agent"]["schema"]
RELAY = FACTS["relay"]
STATUS = FACTS["tower"]["status"]


def path(route, **parts):
    """A radio route's path (its name as core's `at` module has it: `Utterance`, `Feed`, ...), with `{id}` filled."""
    p = FACTS["radio"]["routes"][route]["path"]
    return p.replace("{id}", urllib.parse.quote(parts["id"], safe="")) if "id" in parts else p


def agent_path(route, **parts):
    """An agent route's path (its name as core's `agent::at` module has it: `Events`, `Permission`, ...), with `{id}` filled."""
    p = FACTS["agent"]["routes"][route]["path"]
    return p.replace("{id}", urllib.parse.quote(parts["id"], safe="")) if "id" in parts else p


def relay_path(route, channel, **parts):
    """A relay route's path for a channel (`call`, `queue`, `pull`, `push`, `reply`, `channel`)."""
    p = RELAY["routes"][route].replace("{channel}", channel)
    return p.replace("{id}", urllib.parse.quote(parts["id"], safe="")) if "id" in parts else p


def require_stand_ins(binary=BIN):
    """Stop the suite unless `binary` was built with the `stand-ins` feature, as it states in `airband version
    --json`. A build without it ignores every AIRBAND_STAND_IN_* switch and reads his real logins, keychain and
    network in their place, so a suite that sets one never runs on such a build."""
    if not os.path.isfile(binary):
        sys.exit(f"{binary} is not built. Build it with the stand-ins:\n{BUILD}")
    stated = subprocess.run([binary, "version", "--json"], capture_output=True, text=True)
    try:
        features = json.loads(stated.stdout)["features"] if stated.returncode == 0 else None
    except (ValueError, KeyError, TypeError):
        features = None
    if not isinstance(features, list):
        sys.exit(f"{binary} does not say what it was built with (it has no `airband version --json`). Build it again, with the stand-ins:\n{BUILD}")
    if "stand-ins" not in features:
        sys.exit(f"{binary} was built without the stand-ins feature, so it would act on his real logins and network. Build it with them:\n{BUILD}")


def free_port():
    """A port nothing on this machine listens on now, for a program that takes its port from its settings. Another
    may take it before the program binds it: `harness.Tower` and `harness.Relay` start again on another one when
    theirs ends before it answers."""
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def refusal(body):
    """The refusal a tower answered with (its `refusal` tag), or None when the answer is not one."""
    return body.get("refusal") if isinstance(body, dict) else None


def reason(body):
    """A refusal's words for him, or "" when it carries none or is not a refusal."""
    return (body.get("reason") or "") if refusal(body) else ""


def _hkdf(secret, label, size=32, salt=None):
    """HKDF-SHA256 (RFC 5869), as core derives every key of a pairing."""
    prk = hmac.new(salt if salt is not None else RELAY["schema"].encode(), secret, hashlib.sha256).digest()
    out, block, n = b"", b"", 1
    while len(out) < size:
        block = hmac.new(prk, block + label.encode() + bytes([n]), hashlib.sha256).digest()
        out, n = out + block, n + 1
    return out[:size]


def derive(secret):
    """The channel and the radio's token a pairing secret makes."""
    secret = bytes.fromhex(secret)
    return {"channel": _hkdf(secret, RELAY["labels"]["channel"])[:16].hex(), "radio": _hkdf(secret, RELAY["labels"]["radio"]).hex()}


def keys_of(link):
    """What a pairing link's secret makes (`derive`)."""
    return derive(urllib.parse.parse_qs(urllib.parse.urlparse(link).query)["secret"][0])


class Pairing:
    """Both ends of one pairing secret, as core makes them (crates/airband-core/src/relay.rs): its channel, its
    tokens, and sealing and opening each way. Sealing needs Python's `cryptography` (tools/requirements.txt)."""

    def __init__(self, secret=None, salt=None, raw=None):
        self.secret = secret or os.urandom(32).hex()
        raw, labels = raw or bytes.fromhex(self.secret), RELAY["labels"]
        salt = salt.encode() if salt else None
        self.channel = _hkdf(raw, labels["channel"], salt=salt)[:16].hex()
        self.pull_token = _hkdf(raw, labels["pull"], salt=salt).hex()
        self.radio_token = _hkdf(raw, labels["radio"], salt=salt).hex()
        self._keys = {d: _hkdf(raw, labels[d], salt=salt) for d in ("to_tower", "to_radio", "push")}
        self._tag = _hkdf(raw, labels["notice_tag"], salt=salt)

    @classmethod
    def peer(cls, secret, toward):
        """The keys of one way of a pair of his computers (`Keys::derive_peer`): those toward side `toward`
        ("a" or "b"), which the computer on that side pulls with and the other calls it with."""
        schema = FACTS["peer"]["schema"]
        one_way = _hkdf(bytes.fromhex(secret), FACTS["peer"]["sides"][toward], salt=schema.encode())
        return cls(secret, salt=schema, raw=one_way)

    def _bound(self, direction):
        return f"{RELAY['schema']} {self.channel} {RELAY['labels'][direction]}".encode()

    def seal(self, direction, plain):
        from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
        nonce = os.urandom(RELAY["nonce"])
        return nonce + ChaCha20Poly1305(self._keys[direction]).encrypt(nonce, plain, self._bound(direction))

    def open(self, direction, sealed):
        from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
        n = RELAY["nonce"]
        return ChaCha20Poly1305(self._keys[direction]).decrypt(sealed[:n], sealed[n:], self._bound(direction))

    def notice_tag(self, line):
        """The tag a line's notifications are kept under (`Keys::notice_tag`)."""
        return _hkdf(line.encode(), RELAY["labels"]["notice"], 16, salt=self._tag).hex()
