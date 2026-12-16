"""The logins of a coding tool: two made-up accounts, a@ and b@, in a keychain file of this run's own and a stand-in
for the account service. Listing, allowances, a login that has to be refreshed, and switching. No real login is
read or changed."""
import getpass, json, os, subprocess, time, types

import wire


def security(*args):
    return subprocess.run(["security", *args], capture_output=True, text=True, timeout=15, stdin=subprocess.DEVNULL)


def keychain_made(e):
    """This run's keychain: a file in its folder, under a random password, unlocked for the run. Making one puts it
    in his list of keychains; that list is put back as it was at once, and again when the suite ends whatever
    happened, so nothing looks in it but this run, which names it. The keychain goes at the end, with every item
    in it."""
    listed = security("list-keychains", "-d", "user")
    if listed.returncode != 0:
        return False
    # one path a line, each in quotes
    was = [line.strip().strip('"') for line in listed.stdout.splitlines() if line.strip()]
    password = os.urandom(16).hex()
    e.s.on_end(lambda: security("delete-keychain", e.keychain))
    e.s.on_end(lambda: security("list-keychains", "-d", "user", "-s", *was))
    made = security("create-keychain", "-p", password, e.keychain)
    security("list-keychains", "-d", "user", "-s", *was)
    # no locking after a while: unlocked for as long as the run lasts
    return made.returncode == 0 and security("unlock-keychain", "-p", password, e.keychain).returncode == 0 and security("set-keychain-settings", e.keychain).returncode == 0


def accounts(e):
    s = e.s
    with s.section("Accounts"):
        user, hour = getpass.getuser(), 3_600_000
        who = {"t-a-2": "a@example.com", "t-b-1": "b@example.com"}                       # token -> account
        used = {"a@example.com": {"seven_day": {"utilization": 90.0, "resets_at": "2026-11-25T01:00:00+00:00"}, "five_hour": {"utilization": 30, "resets_at": "2026-11-19T10:00:00Z"}},
                "b@example.com": {"seven_day": {"utilization": 20.0, "resets_at": "2026-11-22T01:00:00+00:00"}, "five_hour": None}}
        refreshed = []

        def answer(h, code, body):
            raw = json.dumps(body).encode()
            h.send_response(code); h.send_header("content-type", "application/json"); h.send_header("content-length", str(len(raw))); h.end_headers(); h.wfile.write(raw)

        def get(h):
            email = who.get(h.headers.get("authorization", "").removeprefix("Bearer "))
            if not email:
                return answer(h, 401, {})
            answer(h, 200, {"account": {"uuid": "id-" + email[0], "email": email}, "organization": {"uuid": "org-" + email[0]}} if h.path.endswith("/profile") else used[email])

        def post(h):
            body = json.loads(h.rfile.read(int(h.headers["content-length"])))
            refreshed.append(body.get("refresh_token"))
            if body.get("refresh_token") != "r-a-1":
                return answer(h, 400, {"error": "invalid_grant"})
            answer(h, 200, {"access_token": "t-a-2", "refresh_token": "r-a-2", "expires_in": 3600})
        if not keychain_made(e):
            return s.skip(["the accounts checks"], "a keychain of this run's own could not be made")
        e.stand_in = types.SimpleNamespace(GET=get, POST=post)
        now = int(time.time() * 1000)
        keychain = lambda *args: security(*args, e.keychain)
        # other logins kept beside his own, so many that the item is past one keychain line: Claude Code writes it as
        # an argument, and so does a switch (a saved login, short, still goes as a line)
        others = {"some-server": "kept", "another": 'a "quoted" \\ value ' * 260}

        def sign_in(email, token, refresh, expires):
            blob = {"claudeAiOauth": {"accessToken": token, "refreshToken": refresh, "expiresAt": expires, "scopes": ["user:inference", "user:profile"]}, "mcpOAuth": others}
            keychain("add-generic-password", "-U", "-a", user, "-s", e.live_item, "-w", json.dumps(blob))
            with open(os.path.join(e.home, ".claude.json"), "w") as f:
                json.dump({"oauthAccount": {"emailAddress": email, "accountUuid": "id-" + email[0]}, "somethingElse": "kept"}, f)
        cli = lambda *args: e.tower.run("accounts", "--tool", "claude-code", *args)
        live_now = lambda: json.loads(keychain("find-generic-password", "-a", user, "-s", e.live_item, "-w").stdout)
        listed = lambda: e.http("GET", f"{wire.path('Accounts')}?fresh=true")
        # a@ is signed in with a login that has already run out (its saved copy will need refreshing), then b@
        who["t-a-1"] = "a@example.com"
        sign_in("a@example.com", "t-a-1", "r-a-1", now - hour)
        # that each is saved by its account is read back below, from the list a radio is given
        s.check("the login in use is saved", cli("save").returncode == 0)
        del who["t-a-1"]
        sign_in("b@example.com", "t-b-1", "r-b-1", now + hour)
        s.check("a second account is saved beside it", cli("save").returncode == 0)
        code, got = listed()
        by = {a["label"]: a for a in (got or {}).get("accounts", [])}
        s.check("a radio is told both accounts, each by its account, and which is in use", code == 200 and set(by) == {"a@example.com", "b@example.com"} and by["b@example.com"]["live"] and not by["a@example.com"]["live"], got)
        s.check("each with how much is used and when it starts again", by and [(l["name"], l["used"]) for l in by["a@example.com"]["limits"]] == [("week", 0.9), ("5 hours", 0.3)]
                and by["b@example.com"]["limits"] == [{"name": "week", "used": 0.2, "resets_at": 1795309200000}], by)
        s.check("a saved login that had run out was refreshed, once", refreshed == ["r-a-1"], refreshed)
        s.check("nothing that could sign in is sent to a radio", not any(secret in json.dumps(got) for secret in ("t-a", "t-b", "r-a", "r-b")))
        code, after = e.http("POST", wire.path("UseAccount"), {"harness": "claude-code", "id": "a@example.com"})
        live = live_now()
        s.check("switching puts the other account's newest login in use", code == 200 and live["claudeAiOauth"]["accessToken"] == "t-a-2" and live["claudeAiOauth"]["refreshToken"] == "r-a-2", after)
        s.check("and leaves the other logins kept beside it alone", live.get("mcpOAuth") == others)
        with open(os.path.join(e.home, ".claude.json")) as f:
            told = json.load(f)
        s.check("Claude Code is told which account it now is, in the record its profile gives, and the rest of its file is kept", told["oauthAccount"]["emailAddress"] == "a@example.com" and told["oauthAccount"].get("organizationUuid") == "org-a" and told["somethingElse"] == "kept", told)
        s.check("the answer shows the new state", {a["label"]: a["live"] for a in (after or {}).get("accounts", [])} == {"a@example.com": True, "b@example.com": False}, after)
        back = cli("use", "2")
        s.check("the account switched away from can be switched back to, by its number in the list", back.returncode == 0 and live_now()["claudeAiOauth"]["accessToken"] == "t-b-1"
                and {a["label"]: a["live"] for a in (listed()[1] or {}).get("accounts", [])} == {"a@example.com": False, "b@example.com": True}, back.returncode)
        # by its refusal, its reason, and that nothing changed; which kind of refusal waits for the tower's typed errors
        code, refused = e.http("POST", wire.path("UseAccount"), {"harness": "claude-code", "id": "nobody@"})
        s.check("an account that is not saved is refused in words, and nothing is switched", code == 409 and wire.refusal(refused) and wire.reason(refused) and live_now()["claudeAiOauth"]["accessToken"] == "t-b-1", refused)
        code, refused = e.http("POST", wire.path("UseAccount"), {"harness": "codex", "id": "x"})
        s.check("the tower's own token is not needed, and an agent's harness that has no accounts says so", wire.refusal(refused) and wire.reason(refused), (code, refused))
        # The tool can leave its account name and other logins in place after signing out.
        # Reproduce that twice so each way of choosing the renewed account starts signed out.
        for via in ("phone", "command line"):
            ended = live_now()
            ended["claudeAiOauth"] = {"loginEnded": "expired", "accessToken": "", "refreshToken": "", "expiresAt": 0}
            s.must("the live login ended", keychain("add-generic-password", "-U", "-a", user, "-s", e.live_item, "-w", json.dumps(ended)).returncode == 0)
            if via == "phone":
                status, result = e.http("POST", wire.path("UseAccount"), {"harness": "claude-code", "id": "b@example.com"})
                ok = status == 200 and any(a["label"] == "b@example.com" and a["live"] for a in (result or {}).get("accounts", []))
            else:
                ok = cli("use", "b@example.com").returncode == 0
            current = live_now()
            s.check(f"the {via} restores the renewed account and preserves other logins", ok and current["claudeAiOauth"]["accessToken"] == "t-b-1" and current.get("mcpOAuth") == others)
