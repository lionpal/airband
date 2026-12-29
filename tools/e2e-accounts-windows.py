#!/usr/bin/env python3
"""End to end on Windows: switching Claude Code's account, the way his phone does it, against a throwaway home
and a stand-in for the account service. No real login is read or changed.

    python tools/e2e-accounts-windows.py

On Windows Claude Code keeps its login in a file, `.credentials.json` in its folder, and names the account in
`oauthAccount` in `.claude.json`; airband keeps the saved logins sealed in its own folder. What is tried is what
Claude Code then reads: both files written whole, in its own form, with the rest of each kept; a login file only
he can read, however readable the folder it is in; the account's name held in place after a switch, when a
session still on the old login writes its own back; and a switch while a process holds the login file open,
the way Claude Code's runtime opens it and the way one that will not share it does.
"""
import ctypes, json, os, subprocess, sys, time, types
from ctypes import wintypes
from http.server import BaseHTTPRequestHandler

sys.stdout.reconfigure(encoding="utf-8", errors="replace")
if os.name != "nt":
    sys.exit("This suite is for Windows.")

import wire
from harness import Suite, steady, until

wire.require_stand_ins()

advapi, kernel = ctypes.windll.advapi32, ctypes.windll.kernel32
advapi.GetNamedSecurityInfoW.argtypes = [wintypes.LPCWSTR, ctypes.c_int, wintypes.DWORD, ctypes.c_void_p, ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p), ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p)]
advapi.GetAclInformation.argtypes = [ctypes.c_void_p, ctypes.c_void_p, wintypes.DWORD, ctypes.c_int]
advapi.GetAce.argtypes = [ctypes.c_void_p, wintypes.DWORD, ctypes.POINTER(ctypes.c_void_p)]
advapi.ConvertSidToStringSidW.argtypes = [ctypes.c_void_p, ctypes.POINTER(wintypes.LPWSTR)]
kernel.LocalFree.argtypes = [ctypes.c_void_p]
kernel.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
kernel.CreateFileW.restype = wintypes.HANDLE
kernel.CloseHandle.argtypes = [wintypes.HANDLE]

SYSTEM, ADMINS, USERS = "S-1-5-18", "S-1-5-32-544", "S-1-5-32-545"
ME = subprocess.run(["whoami", "/user", "/fo", "csv", "/nh"], capture_output=True, text=True).stdout.strip().split(",")[-1].strip('"')
# what lets a file be read: reading its data, or reading or everything as a whole
READS = 0x1 | 0x80000000 | 0x10000000


def readers(path):
    """Everyone the file's own access list lets read it, by SID. A file with no list at all lets anyone."""
    class Size(ctypes.Structure):
        _fields_ = [("count", wintypes.DWORD), ("used", wintypes.DWORD), ("free", wintypes.DWORD)]
    dacl, sd = ctypes.c_void_p(), ctypes.c_void_p()
    # a file, its DACL
    err = advapi.GetNamedSecurityInfoW(path, 1, 4, None, None, ctypes.byref(dacl), None, ctypes.byref(sd))
    if err:
        raise OSError(err, f"no access list for {path}")
    try:
        if not dacl.value:
            return {"everyone"}
        size = Size()
        advapi.GetAclInformation(dacl, ctypes.byref(size), ctypes.sizeof(size), 2)
        out = set()
        for i in range(size.count):
            ace = ctypes.c_void_p()
            advapi.GetAce(dacl, i, ctypes.byref(ace))
            kind, mask = ctypes.c_ubyte.from_address(ace.value).value, ctypes.c_uint32.from_address(ace.value + 4).value
            text = wintypes.LPWSTR()
            advapi.ConvertSidToStringSidW(ace.value + 8, ctypes.byref(text))
            # an access-allowed entry that lets it be read
            if kind == 0 and mask & READS:
                out.add(text.value)
            kernel.LocalFree(text)
        return out
    finally:
        kernel.LocalFree(sd)


def only_him(path):
    """The file can be read by him and by the system itself, no one else."""
    return readers(path) <= {ME, SYSTEM, ADMINS} and ME in readers(path)


def icacls(*args):
    return subprocess.run(["icacls", *args], capture_output=True, text=True)


def held(path, share_delete):
    """The file held open, as a running program holds it: Claude Code's runtime opens files sharing reading,
    writing and deleting; some programs (an editor, a scanner) share no deleting. Its handle, to close."""
    share = 0x1 | 0x2 | (0x4 if share_delete else 0)
    h = kernel.CreateFileW(path, 0x80000000, share, None, 3, 0x80, None)
    if h in (None, wintypes.HANDLE(-1).value):
        raise OSError(ctypes.GetLastError(), f"could not hold {path} open")
    return h


with Suite("accounts-windows") as s:
    who = {"t-a-1": "a@example.com", "t-b-1": "b@example.com"}                       # token -> account
    used = {"a@example.com": {"seven_day": {"utilization": 40.0, "resets_at": "2026-11-25T01:00:00+00:00"}, "five_hour": None},
            "b@example.com": {"seven_day": {"utilization": 20.0, "resets_at": "2026-11-22T01:00:00+00:00"}, "five_hour": None}}

    class Service(BaseHTTPRequestHandler):
        def log_message(self, *a): pass

        def answer(self, code, body):
            raw = json.dumps(body).encode()
            self.send_response(code); self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(raw))); self.end_headers(); self.wfile.write(raw)

        def do_GET(self):
            email = who.get(self.headers.get("authorization", "").removeprefix("Bearer "))
            if not email:
                return self.answer(401, {})
            self.answer(200, {"account": {"uuid": "id-" + email[0], "email": email}, "organization": {"uuid": "org-" + email[0]}} if self.path.endswith("/profile") else used[email])

        def do_POST(self):
            # no saved login here runs out: a refresh is never asked for
            self.answer(400, {"error": "invalid_grant"})
    at = f"http://127.0.0.1:{s.serve(Service).server_address[1]}"
    tower = s.tower("tower", env={"AIRBAND_STAND_IN_ACCOUNTS": at, "AIRBAND_STAND_IN_TOKENS": f"{at}/token"})
    home = tower.home
    claude = os.path.join(home, ".claude")
    os.makedirs(claude)
    creds, account_file = os.path.join(claude, ".credentials.json"), os.path.join(home, ".claude.json")
    # Claude Code's folder somewhere everyone on the computer can read, as a folder of its own outside his profile
    # would be: what airband writes there must still be his alone
    s.must("Claude Code's folder is made readable by every user, for the test", icacls(claude, "/grant", f"*{USERS}:(OI)(CI)R").returncode == 0 and USERS in readers(claude))
    others = {"some-server": {"accessToken": "kept"}}

    def login(token, refresh):
        return {"accessToken": token, "refreshToken": refresh, "expiresAt": int(time.time() * 1000) + 3_600_000, "scopes": ["user:inference", "user:profile"], "subscriptionType": "max"}

    def sign_in(email, token, refresh):
        """Claude Code signed in: its login file as it writes it (one line of JSON) and made his alone, and its
        account file (indented by two) naming the account beside the rest of its settings."""
        with open(creds, "w", newline="") as f:
            f.write(json.dumps({"claudeAiOauth": login(token, refresh), "mcpOAuth": others}, separators=(",", ":")))
        icacls(creds, "/inheritance:r", "/grant:r", f"*{ME}:F", f"*{SYSTEM}:F")
        with open(account_file, "w", newline="") as f:
            f.write(json.dumps({"numStartups": 7, "oauthAccount": {"emailAddress": email, "accountUuid": "id-" + email[0], "organizationUuid": "org-" + email[0]}, "projects": {"C:\\code\\shop": {"allowedTools": []}}, "theme": "dark"}, indent=2))

    def text(path):
        with open(path, "rb") as f:
            return f.read().decode("utf-8")

    def live():
        return json.loads(text(creds))

    def record():
        return json.loads(text(account_file))

    def listed():
        code, got = tower.http("GET", f"{wire.path('Accounts')}?fresh=true")
        return {a["label"]: a["live"] for a in (got or {}).get("accounts", [])}, got

    def switch(email):
        return tower.http("POST", wire.path("UseAccount"), {"harness": "claude-code", "id": email}, timeout=60)

    tower.start()

    with s.section("Saving, and listing"):
        sign_in("a@example.com", "t-a-1", "r-a-1")
        saved = tower.run("accounts", "--tool", "claude-code", "save")
        s.check("the account signed in is saved", saved.returncode == 0, saved.stdout + saved.stderr)
        sealed = os.path.join(home, ".airband", "claude-code", "logins.sealed")
        s.check("sealed in airband's folder, never in the clear", os.path.isfile(sealed) and b"t-a-1" not in open(sealed, "rb").read() and b"r-a-1" not in open(sealed, "rb").read())
        sign_in("b@example.com", "t-b-1", "r-b-1")
        now, got = listed()
        s.check("a radio is told both accounts, and that the one signed in now is in use", now == {"a@example.com": False, "b@example.com": True}, got)
        s.check("nothing that could sign in is sent to a radio", not any(secret in json.dumps(got) for secret in ("t-a", "t-b", "r-a", "r-b")))

    with s.section("Switching to the saved account"):
        code, after = switch("a@example.com")
        s.check("the switch is answered with the new state", code == 200 and {a["label"]: a["live"] for a in (after or {}).get("accounts", [])} == {"a@example.com": True, "b@example.com": False}, (code, after))
        raw = text(creds)
        got = live().get("claudeAiOauth", {})
        s.check("Claude Code's login file holds the saved account's login, whole", {k: got.get(k) for k in ("accessToken", "refreshToken", "scopes", "subscriptionType")} == {"accessToken": "t-a-1", "refreshToken": "r-a-1", "scopes": ["user:inference", "user:profile"], "subscriptionType": "max"} and isinstance(got.get("expiresAt"), int), raw)
        s.check("with the other logins kept beside it", live().get("mcpOAuth") == others)
        s.check("in the form Claude Code reads: one object of JSON, UTF-8 with no byte-order mark", raw.startswith("{") and not raw.startswith("\ufeff") and isinstance(live(), dict), raw[:40])
        s.check("and still only he can read it, in a folder everyone can", only_him(creds), readers(creds))
        rec, raw_rec = record(), text(account_file)
        s.check("the account file names the account, in the record Claude Code wrote for it", rec["oauthAccount"].get("emailAddress") == "a@example.com" and rec["oauthAccount"].get("accountUuid") == "id-a" and rec["oauthAccount"].get("organizationUuid") == "org-a", rec.get("oauthAccount"))
        s.check("and keeps the rest of the file as it was", {k: v for k, v in rec.items() if k != "oauthAccount"} == {"numStartups": 7, "projects": {"C:\\code\\shop": {"allowedTools": []}}, "theme": "dark"}, rec)
        s.check("written as Claude Code writes it: JSON indented by two, no byte-order mark", raw_rec.startswith('{\n  "') and not raw_rec.startswith("\ufeff"), raw_rec[:40])
        s.check("the account switched away from was saved on the way", listed()[0] == {"a@example.com": True, "b@example.com": False}, listed()[1])

    with s.section("Held in place after a switch"):
        # a session still on the old login writes its account back, as Claude Code does when it saves its settings
        old = record()
        old["oauthAccount"] = {"emailAddress": "b@example.com", "accountUuid": "id-b"}
        with open(account_file, "w", newline="") as f:
            f.write(json.dumps(old, indent=2))
        s.check("the account file is set back to the account chosen", until(lambda: record()["oauthAccount"].get("accountUuid") == "id-a", 4), record().get("oauthAccount"))
        s.check("and the rest of the file the session wrote is kept", record().get("theme") == "dark" and record().get("numStartups") == 7, record())
        time.sleep(6)  # the hold is over

    with s.section("Switching back"):
        code, after = switch("b@example.com")
        s.check("the account switched away from can be switched back to", code == 200 and live()["claudeAiOauth"]["accessToken"] == "t-b-1" and record()["oauthAccount"]["accountUuid"] == "id-b", (code, after))
        s.check("with the other logins and settings still kept", live().get("mcpOAuth") == others and record().get("theme") == "dark")
        s.check("and only he can read the login file", only_him(creds), readers(creds))

    with s.section("A switch while the login file is held open"):
        h = held(creds, share_delete=True)
        try:
            code, after = switch("a@example.com")
            s.check("held as Claude Code's runtime holds it, the switch goes through", code == 200 and live()["claudeAiOauth"]["accessToken"] == "t-a-1" and record()["oauthAccount"]["accountUuid"] == "id-a", (code, after))
        finally:
            kernel.CloseHandle(h)
        time.sleep(6)
        before_creds, before_record = text(creds), text(account_file)
        h = held(creds, share_delete=False)
        try:
            code, refused = switch("b@example.com")
            s.check("held by a program that shares no deleting, the switch is refused in words", code != 200 and wire.refusal(refused) and wire.reason(refused), (code, refused))
            print(f"    (in his words: {wire.reason(refused)})", flush=True)
            s.check("and nothing is changed: the login file and the account file are as they were", text(creds) == before_creds and steady(lambda: text(account_file) == before_record, 2))
        finally:
            kernel.CloseHandle(h)
        code, after = switch("b@example.com")
        s.check("let go, the same switch goes through", code == 200 and live()["claudeAiOauth"]["accessToken"] == "t-b-1" and record()["oauthAccount"]["accountUuid"] == "id-b", (code, after))
        s.check("and the list says so", listed()[0] == {"a@example.com": False, "b@example.com": True}, listed()[1])
        time.sleep(6)

    with s.section("Signed out, then switched in"):
        os.remove(creds)
        rec = record()
        rec.pop("oauthAccount")
        with open(account_file, "w", newline="") as f:
            f.write(json.dumps(rec, indent=2))
        code, after = switch("a@example.com")
        s.check("a switch signs Claude Code in to the saved account", code == 200 and os.path.isfile(creds) and live()["claudeAiOauth"]["accessToken"] == "t-a-1" and record()["oauthAccount"]["accountUuid"] == "id-a", (code, after))
        s.check("in a login file only he can read, though the folder lets everyone", os.path.isfile(creds) and only_him(creds), os.path.isfile(creds) and readers(creds))
        time.sleep(6)
