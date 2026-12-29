#!/usr/bin/env python3
"""End to end through a relay: what he says while his computer is away is kept by the relay and reaches the
tower in order, once each, when it is back; and the relay takes nothing on a channel from anyone but its radio.

    CARGO_TARGET_DIR=target/stand-ins cargo build --release -p airband-cli -p airband-relay --features airband-cli/stand-ins && CARGO_TARGET_DIR=target/stand-ins tools/e2e-relay.py
                                                         about a minute and a half, no model calls
    AIRBAND_E2E_DYNAMO=1 CARGO_TARGET_DIR=target/stand-ins tools/e2e-relay.py
                                                         the same, with the relay keeping everything in DynamoDB:
                                                         four throwaway tables, made with the `aws` command as
                                                         it is set up here (AWS_REGION, default us-east-2) and
                                                         deleted at the end

A relay, a tower and a radio, all on this machine, in a throwaway folder. The radio is the terminal client with
a pairing link, which uses the same core as the phone. What the tower did is read from its own page
(`/v1/status`: how it serves the pairing, how each thing he said came), never from its log.
"""
import base64, json, os, subprocess, sys, urllib.parse
import wire
from harness import Stop, Suite, ask, until

wire.require_stand_ins()
# With AIRBAND_E2E_RELAY (and AIRBAND_E2E_ADMISSION if it asks for a key) the same checks run against a relay
# that is already up, such as the live one, on a channel of their own that is closed at the end. What the relay
# keeps cannot be looked at from outside, so those checks are skipped.
LIVE = os.environ.get("AIRBAND_E2E_RELAY")
DYNAMO = None if LIVE or not os.environ.get("AIRBAND_E2E_DYNAMO") else "airband-e2e-" + os.urandom(4).hex()
REGION = os.environ.get("AWS_REGION", "us-east-2")
TABLES = ("-channels", "-waitlist", "-sessions", "-held")
ID_HEADER = wire.RELAY["headers"]["id"]


def aws(*args):
    r = subprocess.run(["aws", *args, "--region", REGION, "--output", "json"], capture_output=True, text=True)
    if r.returncode:
        raise SystemExit(f"aws {args[0]} {args[1]} failed: {r.stderr.strip()[-300:]}")
    return json.loads(r.stdout) if r.stdout.strip() else {}


def dynamo_tables(s):
    """Four throwaway tables, deleted at the end however the suite ends; what the relay is to be started with."""
    print(f"Making four DynamoDB tables in {REGION}: {DYNAMO}-channels, -held, -waitlist, -sessions")
    s.on_end(lambda: ([subprocess.run(["aws", "dynamodb", "delete-table", "--table-name", DYNAMO + name, "--region", REGION], capture_output=True) for name in TABLES],
                      print(f"Deleted the four tables {DYNAMO}-*")))
    one = lambda name: [{"AttributeName": name, "AttributeType": "S"}]
    hashed = lambda name: json.dumps([{"AttributeName": name, "KeyType": "HASH"}])
    for table, key in (("-channels", "channel"), ("-waitlist", "email"), ("-sessions", "hash")):
        aws("dynamodb", "create-table", "--table-name", DYNAMO + table, "--billing-mode", "PAY_PER_REQUEST", "--attribute-definitions", json.dumps(one(key)), "--key-schema", hashed(key), "--tags", "Key=app,Value=airband")
    aws("dynamodb", "create-table", "--table-name", DYNAMO + "-held", "--billing-mode", "PAY_PER_REQUEST", "--attribute-definitions", json.dumps(one("channel") + one("k")),
        "--key-schema", '[{"AttributeName":"channel","KeyType":"HASH"},{"AttributeName":"k","KeyType":"RANGE"}]', "--tags", "Key=app,Value=airband")
    for name in TABLES:
        aws("dynamodb", "wait", "table-exists", "--table-name", DYNAMO + name)
    aws("dynamodb", "update-time-to-live", "--table-name", DYNAMO + "-held", "--time-to-live-specification", "Enabled=true,AttributeName=expires")
    # the relay signs its own requests; here it is lent this machine's identity for the length of the test
    lent = subprocess.run(["aws", "configure", "export-credentials", "--format", "env-no-export"], capture_output=True, text=True).stdout
    return dict(dict(line.split("=", 1) for line in lent.splitlines() if "=" in line), AIRBAND_RELAY_DYNAMO=DYNAMO, AWS_REGION=REGION)


with Suite("relay-e2e") as s:
    relay = None if LIVE else s.relay(**(dynamo_tables(s) if DYNAMO else {})).start()
    base = LIVE or relay.base
    project, got = s.folder("shop"), os.path.join(s.work, "got.txt")
    phone_home = s.folder("phone")
    os.makedirs(os.path.join(phone_home, ".airband"))
    phone_env = dict(os.environ, HOME=phone_home, USERPROFILE=phone_home)
    settings = {"relay": base, "lan": False}  # through the relay only (the last check turns his own network on)
    if os.environ.get("AIRBAND_E2E_ADMISSION"):
        settings["relay_admission"] = os.environ["AIRBAND_E2E_ADMISSION"]
    # a machine on a private network (100.64.0.0/10) would give the phone that address too, and it would go
    # straight; a harness tower leaves those out (harness.Tower), so the relay path is what is proved here
    tower = s.tower(**settings).start()
    if LIVE:
        s.on_end(lambda: tower.run("unpair", "test"))  # closes the channel on the relay (runs before the tower stops)

    def send(text, timeout=180):
        """He types something on the radio: what came of it, as the radio says it ({"sent": ...}), or None."""
        try:
            r = subprocess.run([wire.BIN, "send", text, "--keep-trying", "--json", "--link", link], env=phone_env, capture_output=True, text=True, timeout=timeout)
        except subprocess.TimeoutExpired:
            return None  # it never said what came of it
        lines = r.stdout.strip().splitlines()
        return json.loads(lines[-1]).get("sent") if lines else None

    def outbox():
        """What the phone still holds of what was typed: [(words, stage)], from `outbox.json`
        (crates/airband-radio/src/store/on_disk.rs `Outbox`)."""
        path = os.path.join(phone_home, ".airband", "radio", "outbox.json")
        if not os.path.exists(path):
            return []
        with open(path) as f:
            return [(o["text"], o["stage"]) for o in json.load(f)["outbox"]]

    def received():
        if not os.path.exists(got):
            return ""
        with open(got) as f:
            return f.read()

    def held_items(channel, kind):
        return aws("dynamodb", "query", "--table-name", DYNAMO + "-held", "--consistent-read", "--key-condition-expression", "channel = :c AND begins_with(k, :p)",
                   "--expression-attribute-values", json.dumps({":c": {"S": channel}, ":p": {"S": kind}}))["Items"]

    def held_list():
        """What the relay's folder says it keeps for the channel: its written list."""
        path = os.path.join(relay.data, "held", keys["channel"], "list.json")
        if not os.path.exists(path):
            return []
        with open(path) as f:
            return json.load(f)["items"]

    def kept():
        """The ids of what the relay is keeping for the channel, in the order they came."""
        if DYNAMO:
            return [i["id"]["S"] for i in held_items(keys["channel"], "m#")]
        return [i["id"] for i in sorted(held_list(), key=lambda i: i["seq"])]

    def kept_bytes():
        if DYNAMO:
            return b"".join(base64.b64decode(i["sealed"]["B"]) for i in held_items(keys["channel"], "i#"))
        out = b""
        for i in held_list():
            with open(os.path.join(relay.data, "held", keys["channel"], str(i["seq"])), "rb") as f:
                out += f.read()
        return out

    def post(route, token=None, ident=None, channel=None, body=b"not something the tower's key opens"):
        """A request to the relay as a radio makes it, by hand: with a token or without. (status, body)"""
        headers = {"content-type": "application/octet-stream"}
        if ident is not None:
            headers[ID_HEADER] = ident
        if token:
            headers["authorization"] = f"Bearer {token}"
        return ask("POST", base + wire.relay_path(route, channel or keys["channel"]), body, headers, timeout=10)

    def leave(ident, token=None, channel=None):
        return post("queue", token, ident, channel)[0]

    def came(via):
        """How many things he said the tower answered that came this way (`/v1/status` utterances)."""
        return sum(1 for u in (tower.status() or {}).get("utterances", []) if u.get("via") == via)

    def radios():
        return (tower.status() or {}).get("radios", [])

    paired = tower.run("pair", "test")
    words = [w for w in paired.stdout.split() if w.startswith("airband:")]
    s.must("pairing makes a link", paired.returncode == 0 and words, paired.returncode)
    link = words[-1]
    keys = wire.keys_of(link)
    # the link carries this computer's model exactly as its system gives it, and nothing where it gives none
    model = subprocess.run(["sysctl", "-n", "hw.model"], capture_output=True, text=True).stdout.strip() if sys.platform == "darwin" else ""
    carried = dict(urllib.parse.parse_qsl(link.split("?", 1)[1])).get("model", "")
    s.check("the pairing link carries the computer's model as its system gives it", carried == model, (carried, model))
    stranger = wire.derive(os.urandom(32).hex())  # another pairing altogether, whose channel was never opened here
    # the tower picks a new pairing up on its next look at the settings (every ten seconds): go on once its page
    # says it serves it through the relay, not after a guess at how long that takes
    s.must("the tower serves the new pairing through the relay", until(lambda: tower.link(keys["channel"]) == "relay", 40), tower.paired(keys["channel"]))
    with open(tower.logfile) as f:
        s.check("and its log names the radio by id, not by the name he gave it", '"test"' not in f.read())
    tower.report("a1", project, "checkin", deliver=got)

    with s.section("With the computer there"):
        s.check("what he says goes through the relay to the agent", send("the first thing") == "delivered" and "the first thing" in received(), received()[-200:])
        s.check("the tower has it as come through the relay, answered", came("relay") == 1, (tower.status() or {}).get("utterances"))
        s.check("and the phone lets go of it once the tower has said what came of it", outbox() == [], outbox())

    with s.section("Whether he is there"):
        # a radio says where it stands inside each sealed request; the tower reads that, and nothing else
        s.check("a radio that only types is not on a call", "test" not in radios(), radios())
        on_call = subprocess.Popen([wire.BIN, "radio", "--link", link], env=phone_env, stdin=subprocess.DEVNULL, stdout=open(s.log("radio"), "w"), stderr=subprocess.STDOUT)
        s.on_end(lambda: on_call.poll() is None and (on_call.terminate(), on_call.wait(10)))
        s.check("one that turns reading aloud on says so through the relay, and is on a call", until(lambda: "test" in radios(), 10), (radios(), on_call.poll()))
        on_call.terminate()
        on_call.wait(10)

    with s.section("Only the channel's own radio"):
        refused = post("queue", None, os.urandom(8).hex())
        s.check("a message without a token is refused", refused[0] == 401, refused)
        s.check("and one with a wrong token", post("queue", "0" * 64, os.urandom(8).hex()) == refused)
        s.check("and one with another channel's token", post("queue", stranger["radio"], os.urandom(8).hex()) == refused)
        s.check("a call without the token or with another channel's is refused too", post("call") == refused and post("call", stranger["radio"]) == refused)
        s.check("a channel that does not exist answers the same, with or without a token",
                post("queue", None, os.urandom(8).hex(), stranger["channel"]) == refused and post("call", keys["radio"], channel=stranger["channel"]) == refused)

    with s.section("With the computer away"):
        tower.stop()
        # no wait: the relay calls a tower gone once no pull of its is held open and none is coming back (its held
        # pull's connection went with it; or, where nothing tells the relay that, once a call waited its whole 40 s)
        s.check("the radio leaves it with the relay, for his computer to get", send("the second thing") == "left")
        send("the third thing")
        s.check("the phone keeps both as with the relay, until the computer says what came of them", outbox() == [("the second thing", "Left"), ("the third thing", "Left")], outbox())
        if not LIVE:
            s.check("the relay keeps both, sealed, in the order they came", len(kept()) == 2 and len(kept_bytes()) > 100 and b"second" not in kept_bytes(), kept())
        s.check("and the agent has not had them yet", "second" not in received())
        if not LIVE:
            # the relay's own record of what it could not carry: nothing that was said, and no channel or token whole
            with open(relay.logfile) as f:
                said = f.read()
            s.check("the relay's log holds nothing that was said, and no channel or token whole",
                    keys["channel"] not in said and keys["radio"] not in said and "second" not in said)
            # the same message left twice is kept once: the relay goes by the id the radio gave it
            first = kept()[0]
            s.check("leaving one again under the same id keeps it once", leave(first, keys["radio"]) == 202 and len(kept()) == 2, kept())
            s.check("something without an id is not kept", leave("", keys["radio"]) == 400)
            s.check("and something the tower cannot open is kept like the rest (the relay cannot tell)", leave("ab" * 8, keys["radio"]) == 202 and len(kept()) == 3)

    with s.section("When the computer is back"):
        tower.start()
        s.check("the tower serves the pairing through the relay again", until(lambda: tower.link(keys["channel"]) == "relay", 40), tower.paired(keys["channel"]))
        until(lambda: "third" in received() and (LIVE or not kept()), 30)
        text = received()
        s.check("the agent gets what he said, in the order he said it", 0 < text.find("the first thing") < text.find("the second thing") < text.find("the third thing"), text[-400:])
        s.check("each of them once", text.count("the second thing") == 1 and text.count("the third thing") == 1)
        s.check("and the tower has them as come late, from what the relay kept", until(lambda: came("relay_kept") == 2, 10), (tower.status() or {}).get("utterances"))
        if not LIVE:
            s.check("the relay keeps nothing once it is handed over, the unreadable one included", not kept(), kept())
        s.check("and what he says now goes straight through again", send("the fourth thing") == "delivered" and received().count("the fourth thing") == 1)
        s.check("with the computer's word on each, the phone holds none of them any more", outbox() == [], outbox())

    if not LIVE:
        with s.section("Without the relay"):
            # a radio that has heard where the tower is talks to it straight: the relay can go and the chat goes on.
            # Only a tower that listens on its own network says where it is, so for this the same tower (same keys,
            # same pairing) comes back with the local network on; everything above went by the relay.
            tower.stop()
            tower.write_config(lan=True)
            tower.start()
            s.must("the tower serves the pairing again", until(lambda: tower.link(keys["channel"]) == "relay", 40), tower.paired(keys["channel"]))
            # the radio as it runs on the phone, the whole time: it hears where the tower is while the relay is there
            heard = s.log("feed")
            watch = subprocess.Popen([wire.BIN, "feed", "--json", "--link", link], env=phone_env, stdout=open(heard, "w"), stderr=subprocess.STDOUT)
            s.on_end(lambda: watch.poll() is None and (watch.terminate(), watch.wait(10)))

            def seen(words):
                """The radio has the agent's message with exactly these words (which this suite made)."""
                with open(heard) as f:
                    return any(json.loads(line).get("text") == words for line in f if line.startswith("{"))

            tower.report("a1", project, "said", "said with the relay still there")
            s.must("with the relay still there, the radio hears the agent", until(lambda: seen("said with the relay still there"), 30))
            relay.stop()
            tower.report("a1", project, "said", "said after the relay went")
            s.check("a radio on the tower's own network goes on hearing it with the relay gone", until(lambda: seen("said after the relay went"), 30) and watch.poll() is None)
