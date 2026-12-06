# Adding a client from one he already has

Today every client is paired by running `airband pair` on each computer and scanning or pasting each link. A
second client (the Windows app, a Mac, a second phone) is instead set up from a client he already has: one shows a
code, the other scans it (or pastes its link), he says yes, and each of his computers makes the new client a
pairing of its own and hands it over sealed, so no client but the new one ever holds it. And every client lists
every other (Settings, Clients), so he can disconnect any of them from all his computers at once.

## Who is who

- The **inviter** is a client already paired with his computers. The **joiner** is the new one.
- One of them **shows** a code (a QR, and the same as a link to copy); the other **scans** it (or pastes the link).
  Whichever has the camera scans:

  | Flow | Shows | Scans | Example |
  |---|---|---|---|
  | Join | the joiner | the inviter | a new PC or Mac shows a QR; his iPhone scans it (Settings, Add a device, Scan a code) |
  | Invite | the inviter | the joiner | his PC shows an invitation (Settings, Invite a new device); a new iPhone scans it in its first run |

  Both run the one protocol below; only who shows and who scans changes. Every client can play either role: the
  core gives the same calls to every host.
- **An inviter takes a joiner's code by camera alone, never pasted.** In the join flow the joiner both shows the
  code and compares the check code, so a link sent to him from far away ("Charles's PC") would have him compare a
  stranger's code with the stranger's own screen: his only guard would be a name they chose. So a pasted
  `as=joiner` code is refused ("Scan the code on the device you're adding"), and a joiner's code is shown as a
  QR alone, with no Copy. A joiner may paste an inviter's invitation (the invite flow): there the check code is
  compared on the inviter, which he holds. An inviter with no camera (a PC, a Mac) shows an invitation instead.

## The code

    airband://join?schema=airband.join%2F1&as=joiner&key=<32 bytes, base64url>&relay=<url>&name=<its name>&kind=<phone|mac|pc>&until=<unix seconds>

`as` is the role of the side that shows it; `key` its one-time X25519 public key, made for this code alone and
forgotten when it is done; `relay` where the two meet; `name` and `kind` what the showing side is; `until` when it
stops being good, at most 10 minutes after it is made. It carries no secret: the key is public, and nothing in it
admits anything by itself. It is still treated as a secret where we can (never logged, never kept), as it says
when he is about to pair. A code of a newer `airband.join` is refused as one ("update the app"), as a pairing
link is.

The QR is drawn by the core (`JoinView.qr`, a square of dots), so every host draws the same one. Beside an
invitation (`as=inviter`) is Copy, which puts the same link on the clipboard, for a new device with no camera
to paste: every place that takes a pasted pairing link takes an invitation too (`Desk::pair` starts joining
when it is one). A joiner's code has no Copy, and `Desk::pair` refuses one. The link is short-lived and opens
nothing by itself, and is still never logged or kept.

The joiner drops a code past `until` by its own clock, and the inviter likewise: a stale photo of an invitation
opens nothing on either side, not only at the computers.

## The meeting

The two sides cannot reach each other, so they meet at the relay (`airband.relay/1`, new routes):

| Route | Who | Meaning |
|---|---|---|
| `PUT /v1/meetings/{m}` | the side that shows | Open it, until `x-airband-until` (10 minutes at most). 409 when it is open already. |
| `POST /v1/meetings/{m}` | either | Leave one sealed message (16 KB at most). |
| `GET /v1/meetings/{m}?after=<n>` | either | The messages after the `n`th, held open up to 25 s. |

`m` is the first 32 hex characters of SHA-256 of `"airband.join/1 meeting"` and the shown key: only one who has
the code knows where they meet. A meeting holds 8 messages at most and is forgotten 10 minutes after it was
opened (or when the relay restarts: he shows a new code). Limits, 429: 20 meetings opened from one internet
address in an hour, 60 messages a minute. The relay sees sealed bytes, sizes and times; it keeps nothing on disk.

What is said there, each a JSON message, everything but `hello`'s key sealed:

1. **hello** (the scanner): `{ "hello": <its one-time public key>, "from": "scanner", "box": … }`. Both now have
   `K = HKDF-SHA256(salt "airband.join/1", X25519(own secret, other's key), info = shown key ‖ scanner's key)`.
   `box` is `{ name, kind, device }` sealed (below): what the scanner is, and its device id (below).
   **Only the first hello counts.** The shower takes the first hello and no other: a second hello, from anyone,
   ends the meeting on both sides ("Someone else used this code. Show a new one."), and nothing is paired. It
   never falls back to the other.
2. **yes** or **no** (the side that compared the code): sealed under K.
3. **pairings** (the inviter): sealed under K, `{ pairings: [{ computer, sealed }], missed: [{ computer, why }] }`.
   Each `sealed` is the new pairing link, sealed by that computer to the joiner's key alone (below): the inviter
   carries it and cannot open it.
4. **paired** (the joiner): sealed under K, `{ computers }`: what it now has, so the inviter can say so.

**Sealing.** Each direction has a key of its own, `HKDF-Expand(K, "airband.join/1 shower→scanner")` and
`"… scanner→shower"`, so one side's message is never taken for the other's, and each message is
XChaCha20-Poly1305 under a random 24-byte nonce of its own: at 192 bits two nonces never meet, so the same words
sealed twice are two different messages (tested).

**The check code** is six digits, `HKDF-Expand(K, "airband.join/1 code")` read as a number below a million, shown
`482 193`. Both sides show it from the moment of hello. It comes from the secret only the two holders of the
keys can make, so nobody else can choose it, and neither side can pick it: the shown key was fixed in the code
before the scanner's key existed.

## Who confirms what

Two things are needed before any computer is asked, and each is a tap of his:

- **The side that showed the code compares the check code** with the one the scanner shows, and says it matches.
  The scanner took the shown key straight from the code, but the shower got the scanner's key through the relay:
  this is what proves the key it got is the scanner's.
- **The inviter says yes to adding the joiner**, on a screen that names the joiner and its kind ("Add Charles's
  PC, a PC, to your computers?"), lists the computers it will be added to, and says "Only add a device in front
  of you." His yes needs the device's own unlock first (below).

**The owner's check.** His yes to Add, and to Disconnect, needs the device's own unlock: Face ID or the passcode
on an iPhone (`LAPolicy.deviceOwnerAuthentication`), Touch ID or the password on a Mac, Windows Hello on a PC
(`UserConsentVerifier`; where Windows has none set up, the confirm alone). An unlocked phone left on a table does
not add a client in two taps. `JoinView.owner` and the disconnect's `owner` say when it is needed; the host checks
before `join_yes` and `disconnect_client`.

In the join flow (PC shows, phone scans) these are two screens: the phone asks "Add PC?" and the PC asks "Does
your phone show 482 193?". In the invite flow (PC shows, new phone scans) they are one: the PC asks "Add iPhone?
It shows 482 193" and the new phone shows the code and waits. The inviter asks the computers only once both are
yes. A code scanned by accident pairs nothing: nothing happens until he says yes on both.

## What each computer does

The inviter asks each of its computers, over the sealed channel it already has with it:

`POST /v1/radio/clients/add` `{ key, name, kind, device, until }` → `{ name, computer, sealed }`, or a refusal.

The tower makes a pairing exactly as `airband pair <name>` would (a new secret; through its relay, or with none
at its own addresses), under the joiner's name made unique among its pairings ("PC", then "PC 2"), and keeps with
it the joiner's kind, its device id, when it was added and by which client. It answers with the link sealed to
`key` and the name it gave the pairing. The seal: an X25519 key of the tower's own made for this answer alone,
`HKDF-SHA256(salt "airband.join/1 sealed", X25519, info = the tower's one-time key ‖ the joiner's key)`, and
XChaCha20-Poly1305 with the computer's name as associated data. The joiner opens each entry under the name of
the computer it is filed under, and refuses a link that does not open under it or whose own name
(`Pairing::computer`) is another: one computer's pairing is never taken for another's. The same `key` asked again gets the same pairing again, sealed afresh (a retry is not a second
client).

It is refused (`told`, with why) when:
- the request did not come sealed with a pairing's key (relay or own network). The tower's own token, and a
  radio's token on this computer, are what agents on this computer can read: neither can add a client
  (`not_allowed`);
- `until` has passed by the tower's clock, or is more than 15 minutes ahead;
- 10 clients were added from clients in the last day, or it already has 32 pairings.

The tower never decides to add a client and never asks him: it does what the inviter asks once he said yes. No
agent route, MCP tool or hook can ask it (the route takes only a sealed radio request). It logs one line,
`client "PC" added at the request of "phone" (a1b2c3)`, never the link.

A tower that does not have the route (older than this) answers not found: the inviter shows that computer as
"Update airband on studio to add clients from here" and goes on with the others.

## The joiner

Once **pairings** comes and opens under K, the joiner opens each link with its own one-time key and pairs with
each as if it had been pasted (`Desk::pair`), then says **paired**. A link that does not open, or is not a
pairing link, is left out and named. Then both forget their one-time keys and the meeting.

## Clients

Settings → Clients, below Connection and Accounts, on every client: every client paired with any of his
computers, the one he is using first ("This PC"), each with its name, its kind, the computers it is paired with,
and when it was last seen.

`GET /v1/radio/clients` → `{ clients: [{ id, name, kind?, device?, added?, added_by?, seen?, you }] }`: the
tower's pairings. `id` is a short tag of the pairing (from its channel, never the channel or secret); `you` marks
the one asking. `seen` is when it was last heard from (kept to the minute). A radio tells each computer which
device it is once per connection, `POST /v1/radio/clients/me` `{ device, kind, name }`, so pairings made by
`airband pair` are grouped too: the desk puts one client's pairings on all computers in one row by `device`, and,
for one that has not said, by name.

**A device id is a label, not who it is.** It only puts rows together. Disconnect acts on each computer's own
pairing ids, the ones that row was made of, never on "every pairing with device X": a client that said another's
device id would only share its row, and one Disconnect could never remove both.

`POST /v1/radio/clients/remove` `{ id }` → `Done`: unpair that client from this computer, as `airband unpair` does
(the relay closes its channel, and it is told it was disconnected). Sealed requests only, as for adding. A client
cannot remove itself this way: it uses Forget.

The desk asks every computer the client is paired with that this client is also paired with. Before, he
confirms: "Disconnect iPhone? It can no longer reach studio and linux. To use it again, pair it again." When
the one removed is the only phone, it says also "You won't get notifications on a phone until you pair one."
When it is paired with a computer this client is not, it says "It stays paired with linux: this PC isn't
paired with it." Every tower logs it (`client "iPhone" removed at the request of "PC"`), and each client's list
shows it gone the next time it is drawn.

## The security, plainly

- **(a) He confirms, seeing what joins.** What confirms always names the joining client and its kind, and needs
  his tap. Scanning or pasting a code by mistake pairs nothing.
- **(b) The check code.** Compared on the side that showed the code, which in the invite flow is the inviter;
  no computer is asked until he says it matches there. It is six digits from the secret the two one-time keys
  make (with both keys in what is hashed), so neither side, and not the relay, chooses it.
- **(c) The meeting** is for one pairing, ends within 10 minutes, and is forgotten. Only the first hello counts;
  a second ends it. The relay sees only sealed
  messages. If it put a key of its own in place of the scanner's, the shower's check code would not match the
  scanner's, and he would say no. It can drop messages: then nothing is paired.
- **(d) An ordinary pairing.** What a computer makes is a pairing of the joiner's own, with a new secret, exactly
  as `airband pair` makes one, and is removed on its own (Clients, or `airband unpair`). Disconnect in Clients
  unpairs it from every computer this client can reach.
- **(e) The tower never decides.** Adding and removing clients is his act on a client. The tower takes it only
  sealed with a paired client's key, never from its own token or an agent; there is no MCP tool, hook or agent
  route for it.
- **(f) Nothing shown admits anyone.** Neither the QR nor the invitation link carries a secret: someone who
  photographs it gets a public key and a place to meet. To use it he would have to get through both of his
  confirmations: his yes on the inviter, and a check code that matches.
- **Remote phishing.** A joiner's code is never pasted into an inviter: it is scanned from the device in front
  of him. And his yes to Add needs the device's owner check.
- **Replay.** A sealed request is answered once and only within two minutes (`airband.relay/1`); the same key
  asked again gets the same pairing; `until` ends a code, on both clients and at each computer.
- **A revoked client** can ask nothing: its pairing is gone, so its channel is no longer served. Clients it added
  stay paired: each is its own, and is removed on its own.
- **Limits.** One meeting per code; 8 messages; the tower's 10 a day and 32 pairings in all; the relay's limits
  above.
- **The new client's secrets** go from each computer to the joiner sealed to the joiner's key alone. The inviter,
  the relay and the meeting never hold one.

## Versions

- `airband.join/1` is new: the code and the meeting's messages.
- The radio routes `clients/add`, `clients`, `clients/me` and `clients/remove` are added within `airband.radio/9`,
  as `POST peer` and `POST hide` were: a tower that does not have them answers not found, and the client says to
  update airband on that computer. Nothing an older radio or tower says changes meaning.
- The meeting routes are new routes of the relay. A relay without them answers not found, and the client says
  this relay cannot add clients yet.
- A pairing's new fields (`kind`, `device`, `added`, `added_by`) are optional in the tower's `config.json`; an
  older tower drops them when it rewrites the file, and loses only what Clients shows.

## The core's calls (every host, as is)

In `crates/airband-radio/src/desk/joining.rs` and `desk/clients.rs`:

- `Desk::join_show(role: JoinRole) -> JoinView`: show a code, as the joiner (`Joiner`) or the inviter (`Inviter`).
- `Desk::join_scan(code: String) -> JoinView`: he scanned a code with the camera. Only a camera calls it.
  A pasted code goes to `Desk::pair`, which takes an invitation and refuses a joiner's code.
- `Desk::join_view() -> Option<JoinView>`: what to draw now; `DeskHost::changed` says when it changes.
- `Desk::join_yes()`, `Desk::join_cancel()`: his answer on the screen that asks.
- `Desk::join_keep() -> LinksNow`: the joiner's new pairings, for the host to keep as after `pair`; called when
  `JoinView.keep` is set.
- `Desk::clients() -> ClientsView` (blocks: off the main thread): the list, its words, and for each one that can
  be disconnected, the confirmation's words.
- `Desk::disconnect_client(id: String) -> String`: what came of it, in words.
- `join_words(on: DeviceKind) -> JoinWords`: the words around them that are in no view: the first run's "I already
  use airband on my phone", the Settings rows and their buttons, Clients and its line, what the system unlock says
  it is asked for, Copied.
- `is_join_code(text) -> bool`: whether a scanned code is one of these (the scanner's filter; the core still checks it).
- `Desk::demo_join(stage)`: development builds and UI tests only. In the demo, pretend clients in Clients and a
  pretend adding at `stage` (`joiner-showing`, `joiner-asking`, `joiner-checking`, `inviter-showing`,
  `inviter-asking`), with a real adding's words and no meeting. Nothing when a computer of his is paired.
  `Desk::demo_join_arrives()`: the pretend new device comes to the pretend invitation (`inviter-showing`).

`JoinView` is `{ stage, title, body, qr?, link?, code?, joining?, computers, yes?, no, copy?, owner, keep, waits }`: every word
from the core; `stage` (`showing`, `checking`, `asking`, `working`, `done`, `failed`) only to choose a layout.
`qr` is `{ size, dots }` (`size` by `size` booleans, row by row). `computers` is each computer with where it
stands ("added", "waiting", "update airband on linux"). `ClientsView` is `{ title, rows: [{ id, name, kind, icon,
computers, seen, you, disconnect? }], note?, empty }` (`note` names computers that could not be asked), `disconnect` being `{ button, title, message, confirm, owner }`.
`owner` says the owner's check is needed before the answer is given.

**An invitation outlives its screen.** He leaves the invitation's screen to send its link (on the phone, airband
itself is often where he sends it). `waits` is set on an invitation no device has come to yet (or one that ran
out waiting): leaving its screen does not cancel it, and the host draws it only on its own screen. It waits
until it runs out (`until`, ten minutes) or he cancels it there; a dropped connection meanwhile does not end it
(it listens again). Once the new device comes, `waits` is false and the host shows the adding (check code, Add
behind the owner's unlock, Cancel) over whatever screen he is on. Opening the invitation's screen again shows
the same invitation; one that ran out gives way to a new one. A new device's own code (`joiner`) is scanned in
front of it, so leaving that screen still cancels it.

## Windows

- **First run, first screen**: under Continue, a second button, "I already use airband on my phone". It skips the
  setup steps and shows the join code large: "Open airband on your phone, then Settings → Add a device → Scan a code,
  and scan this" (no Copy: a joiner's code is scanned). Then "Does your phone show 482 193?" with It matches and Cancel, then
  "Paired with studio and linux."
- **First run, last screen**: the QR beside Paste link. Where the code cannot be shown at all (no relay with
  meetings), the card goes quietly and Paste link is the way.
- **Settings → Pair a computer**: offers the same code, beside the paste box (which takes an invitation link too).
- **Settings → Invite a new device**: shows an invitation (inviter) with Copy link; on hello, "Add iPhone? It shows
  482 193" with Add and Cancel (Windows Hello first), then each computer as it is added.
- **Settings → Clients**: the list, with Disconnect on each other client and a ContentDialog to confirm.

Drawn as the first run and the pairing panel are, with their type sizes, spacing and buttons, and the core's
words.

## iPhone and Mac (for the Mac's agent)

- **Scanner** (`Scanner.swift`): a scanned `airband://join?` goes to `desk.join_scan(code)`, a pairing link to
  `desk.pair` as now. A pasted one goes to `desk.pair`, which takes an invitation and refuses a joiner's code.
- **Owner check**: when `JoinView.owner` is set, `LAContext.evaluatePolicy(.deviceOwnerAuthentication)` before
  `join_yes()`; the same for `disconnect.owner` before `disconnect_client`.
- **Settings → Computers → Add a computer** (iPhone): Scan a code and Paste a link, for `airband pair`'s code or
  link only; on a Mac, Paste a link. His airband apps are apart from it, under Devices.
- **Settings → Devices → Add a device**: Invite a new device; and, as the new one, Scan a code (iPhone) or Show a
  code for your phone (Mac), and Paste an invitation.
- **Settings → Add a device → Scan a code** (iPhone): opens the scanner. After a scan, a sheet drawn from
  `join_view()`: `asking` shows `title` ("Add PC?"), `body` (its kind and which computers), the check code large,
  and `yes`/`no` as buttons; `working` and `done` list `computers` with their states; `failed` shows `body` and
  Close. Close calls `join_cancel()` if not done.
- **First run** (iPhone): a secondary button "Already using airband on a computer?" opens the scanner (paste
  offered too). After the scan the sheet shows `checking`: the check code large and "Check that your computer
  shows the same code", then `done`. When `keep` is set, call `join_keep()` and keep the links as after `pair`.
- **Mac**: Settings → Add a device → Invite a new device (`join_show(Inviter)`, with Copy link), and in the first run and the
  pairing sheet the join code (`join_show(Joiner)`, QR alone). A Mac has no scanner: it pastes invitations.
- **Settings → Devices → Clients** on both, above Add a device, from `clients()`: a row per client with its icon
  by `icon`, `name`, `computers` and `seen`; `you` first and with no Disconnect; Disconnect asks with
  `disconnect`'s words, then `disconnect_client(id)` and shows what it says.
