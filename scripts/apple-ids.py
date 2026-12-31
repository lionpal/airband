#!/usr/bin/env python3
"""Make sure Apple knows the app's three identifiers and what each may do.

    scripts/apple-ids.py

  dev.airband.app          the app: push notifications, the App Group group.dev.airband
  dev.airband.app.notify   its notification extension, which opens a sealed notification on the phone: the
                           same App Group
  dev.airband.app.widgets  its tile and banner: the same App Group, where the tile reads what it shows

One thing Apple's API cannot turn on (it refuses the name): Communication Notifications, which lets a
notification carry the agent's badge as a sender's picture. That is a tick box at developer.apple.com →
Certificates, Identifiers & Profiles → Identifiers → dev.airband.app. scripts/testflight.sh sees whether it is on.

The App Groups capability is turned on here, but Apple's API has no way to make the group itself or to say
which group an identifier belongs to. Once, by hand: developer.apple.com → Identifiers → App Groups → + →
group.dev.airband; then on dev.airband.app, dev.airband.app.notify and dev.airband.app.widgets, App Groups →
Configure → tick it.
scripts/testflight.sh checks that both signing profiles carry it.

    scripts/apple-ids.py certificate <serial>                the id of a signing certificate
    scripts/apple-ids.py mac-profile <certificate id> <file>   a Mac App Store profile (scripts/testflight-mac.sh)

Safe to run again: what is already there is left alone. Uses the App Store Connect API key named in the
environment (ASC_KEY_ID, ASC_ISSUER_ID, ASC_KEY_PATH), as scripts/testflight.sh does. Needs PyJWT with
cryptography (pip3 install 'pyjwt[crypto]').
"""
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

import jwt

API = "https://api.appstoreconnect.apple.com/v1"
IDS = {
    "dev.airband.app": ("airband", ["PUSH_NOTIFICATIONS", "APP_GROUPS"]),
    "dev.airband.app.notify": ("airband notifications", ["APP_GROUPS"]),
    "dev.airband.app.widgets": ("airband widgets", ["APP_GROUPS"]),
    "dev.airband.app.watchkitapp": ("airband watch", []),
}


def token():
    key = open(os.environ["ASC_KEY_PATH"]).read()
    claims = {"iss": os.environ["ASC_ISSUER_ID"], "iat": int(time.time()), "exp": int(time.time()) + 600, "aud": "appstoreconnect-v1"}
    return jwt.encode(claims, key, algorithm="ES256", headers={"kid": os.environ["ASC_KEY_ID"]})


def call(method, path, body=None):
    req = urllib.request.Request(API + path, method=method, data=json.dumps(body).encode() if body else None)
    req.add_header("Authorization", "Bearer " + token())
    req.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(req, timeout=30) as res:
            text = res.read()
            return json.loads(text) if text else {}
    except urllib.error.HTTPError as e:
        detail = "; ".join(err.get("detail", "") for err in json.loads(e.read() or b"{}").get("errors", []))
        sys.exit(f"✗ Apple refused {method} {path.split('?')[0]} ({e.code}): {detail}")


def certificate(serial):
    """The id Apple knows a signing certificate by, from its serial number: for asking for a profile made with
    that certificate and no other."""
    found = call("GET", "/certificates?limit=200")
    for c in (found or {}).get("data", []):
        if c["attributes"].get("serialNumber", "").upper().lstrip("0") == serial.upper().lstrip("0"):
            print(c["id"])
            return
    sys.exit(f"Apple has no certificate with serial {serial} for this team")


def mac_profile(certificate_id, out):
    """A Mac App Store profile for dev.airband.app (the Mac app is the same app as the iPhone's), made with that
    certificate and no other, written to `out`. Each run makes a new one and deletes the ones it made before,
    which Apple lists by the name it is given."""
    import base64
    name = "airband mac app store"
    bundle = [b for b in call("GET", "/bundleIds?filter[identifier]=dev.airband.app&limit=50")["data"] if b["attributes"]["identifier"] == "dev.airband.app"][0]["id"]
    for old in call("GET", f"/profiles?filter[name]={urllib.parse.quote(name)}&limit=50")["data"]:
        call("DELETE", f"/profiles/{old['id']}")
    made = call("POST", "/profiles", {"data": {"type": "profiles", "attributes": {"name": name, "profileType": "MAC_APP_STORE"}, "relationships": {
        "bundleId": {"data": {"type": "bundleIds", "id": bundle}},
        "certificates": {"data": [{"type": "certificates", "id": certificate_id}]}}}})
    with open(out, "wb") as f:
        f.write(base64.b64decode(made["data"]["attributes"]["profileContent"]))
    print(made["data"]["attributes"]["name"])


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "certificate":
        return certificate(sys.argv[2])
    if len(sys.argv) == 4 and sys.argv[1] == "mac-profile":
        return mac_profile(sys.argv[2], sys.argv[3])
    for identifier, (name, wanted) in IDS.items():
        found = [b for b in call("GET", f"/bundleIds?filter[identifier]={identifier}&limit=50")["data"] if b["attributes"]["identifier"] == identifier]
        if found:
            bundle = found[0]["id"]
        else:
            made = call("POST", "/bundleIds", {"data": {"type": "bundleIds", "attributes": {"identifier": identifier, "name": name, "platform": "IOS"}}})
            bundle = made["data"]["id"]
            print(f"✓ registered {identifier}")
        have = {c["attributes"]["capabilityType"] for c in call("GET", f"/bundleIds/{bundle}/bundleIdCapabilities")["data"]}
        for capability in wanted:
            if capability in have:
                continue
            call("POST", "/bundleIdCapabilities", {"data": {"type": "bundleIdCapabilities", "attributes": {"capabilityType": capability, "settings": []},
                                                            "relationships": {"bundleId": {"data": {"type": "bundleIds", "id": bundle}}}}})
            print(f"✓ {identifier}: {capability} turned on")
        print(f"✓ {identifier}: {', '.join(sorted(have | set(wanted))) or 'no capabilities needed'}")


if __name__ == "__main__":
    main()
