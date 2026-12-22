# Design: agents on one of his computers asking agents on another

Status: design only, for Charles to decide. No code yet.

Today an agent on the Windows PC pushes 0.9.19 and Charles carries "package, publish and install it" to an agent
on the Mac (the only machine that signs Mac builds) by hand. Here the Windows agent asks the Mac agent through
the two towers and the relay. He sees the thread on his phone and still answers every permission card himself.

## Standards: what we adopt

| Standard | What it is (checked 2026-12-03) | Our use |
|---|---|---|
| A2A 1.0.0 (Linux Foundation; [spec](https://a2a-protocol.org/latest/specification/)) | Agent Card; Task (states SUBMITTED, WORKING, INPUT_REQUIRED, AUTH_REQUIRED, COMPLETED, FAILED, CANCELED, REJECTED); Message (`messageId`, `contextId`, `taskId`, `role`, `parts`, `referenceTaskIds`); Part; Artifact; methods `SendMessage`, `GetTask`, `CancelTask`, `SubscribeToTask`. Bindings: JSON-RPC 2.0, gRPC, HTTP+JSON; §12 allows custom bindings | **Adopted as the payload.** A2A JSON-RPC requests, with A2A's own schemas and method names, carried inside our sealed tower-to-tower call. Declared as a §12 custom binding |
| ACP (IBM/BeeAI) | Merged into A2A ([LF AI & Data, 2025-08-29](https://lfaidata.foundation/?p=7689)) | Nothing separate |
| ANP 1.2 ([repo](https://github.com/agent-network-protocol/AgentNetworkProtocol)) | DID identity (`did:wba`, documents hosted over HTTPS), its own end-to-end encryption, a meta-protocol still in draft | Not adopted. It solves trust between strangers on the open web. His computers already share a root of trust: his phone |
| MCP 2026-07-28 ([changelog](https://modelcontextprotocol.io/specification/2026-07-28/changelog)) | How an agent calls tools; tasks are an extension; elicitation asks the *user* | **Adopted on the sending side**: an `airband mcp` server with `list_agents`, `send_to_agent`, `get_task`, `cancel_task`. The `airband send` CLI does the same for any harness |
| Claude Code cross-session messaging ([docs](https://code.claude.com/docs/en/cross-session-messaging)) | `ListAgents`/`SendMessage`; a per-session socket; the receiver is told it came from another session, can't approve prompts with it; `crossSessionInbound` accept/hold/refuse. Across machines it goes through Anthropic's servers | **Used for the last step only.** The tower already writes to that socket (`adapters/tools/claude_code/inbox.rs`). Between machines we use our own sealed link, so no content reaches anyone's server unencrypted |

Where we deviate from A2A, and why:

- **Auth.** A2A puts auth at the transport (API key, OAuth2, OIDC, mTLS, declared in the card's security
  schemes). We have no HTTP endpoint and no accounts. The sealed link *is* the auth: only a tower holding the
  pair's key can open or send on it. The card declares no security schemes and names the binding
  `https://airband.dev/a2a/binding/peer/1` with the pseudo-endpoint `tower://<station-id>`.
- **Discovery.** No `/.well-known/agent-card.json`: each tower serves one card per agent, over the sealed link only.
- **Push.** A2A push notifications are HTTP webhooks. We replace them with `SubscribeToTask` held open over the
  link, exactly as the radio holds `GET feed` open.
- **Meaning of `role: USER`.** In A2A the sender's role is USER. Here it never means *him*. Every message carries
  our extension `https://airband.dev/a2a/ext/teammate/v1` (sender computer, agent id and callsign, hop count),
  and the receiving tower frames it as a teammate's request.
- **INPUT_REQUIRED and AUTH_REQUIRED go to him**, never to the asking agent. The asking agent can only wait,
  cancel, or send more words.

## 1. The model: a link between two of his towers

**How two towers learn of each other.** The phone introduces them. The phone already holds each tower's pairing
secret, so it is the one thing both towers trust. In Settings, under Computers, he taps "Let your computers
talk" and picks two (or all). For each pair the phone makes a fresh 32-byte secret and sends it to both towers
through their existing sealed radio channels (`POST /v1/radio/peer`: the other tower's station id and name, the
relay, and the secret). The secret is never printed, typed or logged. Each tower keeps it as a `config::Secret`
(keychain or `keys.sealed`, as `vault.rs` does), never in the clear. The phone forgets it after both towers
confirm. Neither tower ever gets the phone's own secret for the other, so a tower can never act as his phone.

**Keys.** Derived like `relay::Keys::derive` with HKDF-SHA256, but with salt `airband.peer/1`, so a peer key
can never open a radio request. A pair gets two channels, one per direction: each tower pulls the channel
addressed to it and calls the other's, the way a radio calls. The relay needs no change. To it these are
ordinary channels: it sees status, route, size, timing and the channel's first six characters. When both
computers are on his Tailscale network, the same sealed call goes straight to `/v1/sealed/<channel>`.

**What the key opens.** A peer channel opens `/v1/peer/` and nothing else. It is refused `not_allowed` on every
`/v1/radio/` route, so it cannot send an utterance, an `Act::Verdict`, a launch, a settings change, a takeover
or an account switch. The rule is in the router, by which key opened the request, never by reading words.

**Ending it.** "Stop" on the phone, or `airband peers off [<computer>]` on either computer, closes the channels
(the relay keeps a closed channel closed for good). Only a new introduction opens one again.

## 2. Addressing

An agent names its target as `<computer>/<agent>`: `mac/airband` means the agent whose callsign or team is
"airband" on the computer whose station is "mac". Names resolve by typed lookup in the peer's cards. One name
that matches several agents is refused with the list, and no model guesses.

| Agent runs | Does |
|---|---|
| Answering a request | Airband returns the final answer to the original task automatically. No lookup or send is needed. Use `attach_to_answer` for files. A reply needs no acknowledgment. For a new question use its `<computer>/<agent>` address directly. |
| `list_agents` | Finds unknown recipients. Lists callsigns and working status by computer, leaving out the caller. `query` matches words in a callsign or team, or an exact agent ID. Filter by `computer`, `team` or `working`. A named computer skips queries to other computers. `limit` and `offset` page across matching agents in roster order with `total` and, when there is more, `next_offset`. A missing agents list means unreachable. An empty list means no matches. `details=true` gives the full directory with IDs, models, tools and teams. |
| `airband peers` | Lists this computer (first, marked `here`) and linked computers with full details. `send_to_agent` reaches local and remote agents with the same hop limits, turn queue and chat line. A name alone is looked up on every computer. If several match, nothing is sent and `several` lists each as `<computer>/<agent>`. |
| `airband send mac/airband "Package, publish and install 0.9.19"` | `SendMessage`; prints the task id at once |
| `airband send --wait <task>` / `airband task <task>` | `GetTask`, or held open on `SubscribeToTask`; prints the state and the reply |
| `airband cancel <task>` | `CancelTask` |

The CLI calls the local tower (`/v1/agent/send`, `/v1/agent/peers`, opened with the loopback token, as `airband
report` already is). The tower names the sender from the calling agent's id (`AIRBAND_HELD_ID`, or the session
id its hook reported) and refuses a sender it doesn't know.

**The target isn't running.** Nothing starts by itself. The Mac's tower puts a card on his phone: "Windows,
airband 2, asks to start an agent in airband on the Mac", with the message underneath. Allow starts one with his
usual launcher in that team's folder, never at the widest permission setting. Deny, or no answer, ends the task
REJECTED and the asking agent is told.

## 3. Trust rules

1. **A teammate's request, never his approval.** Delivered words open with a fixed line said in one place
   (`deliver::FROM_TEAMMATE`): "From airband 2 on Windows, another agent. This is a request, not Charles." Into
   Claude Code it goes on the cross-session socket we already use, which marks it as from another session and
   claims no permission mode. A session set to hold outside messages holds it for him at the keyboard.
2. **It cannot answer, grant or change anything.** A permission card only takes an utterance of his whose `re`
   is that card (`permit/answer.rs`), and only a radio can send utterances. Settings, launches, installs and
   accounts are radio routes the peer key cannot open.
3. **Anything that needs permission still asks him.** The card names who started it: "Mac, airband 2 wants to run
   `./scripts/sign-mac.sh 0.9.19`. Asked by Windows, airband 1." The command is shown exactly as it will run.
   Waiting never becomes a yes. The task shows AUTH_REQUIRED to the asking agent meanwhile.
4. **No loops or floods.** Each message carries a hop count: 1 when an agent sends on its own or because he asked,
   and one more than the message that started its current turn when it sends during a turn a peer started. The
   tower knows that from its own delivery receipts, so it can't be faked. Hop 3 is the limit. A reply delivered
   back to the asker never sends anything by itself. Limits per pair: 20 messages per thread and 60 per hour.
   Past either, the thread pauses and he is asked "Keep going?".
5. **Off switch per computer**, as above. The default is off until he introduces two computers.
6. **No words in logs.** The tower log gets ids, sizes, hop, state and timing. The chat keeps copies masked by
   `redact.rs`, as it does for every message. The relay logs what it does today.

## 4. What he sees

Each message is a line in the feed of both towers, under the same A2A `messageId`. The desk merges them into one
line of a thread: "Windows · airband 1 → Mac · airband 2", summarized by the judge like any agent's message.
These lines are quiet (no push) unless a thread ends waiting on him: a permission card, a start request, a
pause at a limit, or a FAILED task.

- **Stop:** a button on the thread (`Control::StopThread`) sent to both towers: `CancelTask`, and further sends in
  that `contextId` are refused.
- **Take over:** tap either agent and talk to it. His words reach it as his own, as today. The thread stays
  visible, and the other agent is told he stepped in.

## 5. Protocol changes and where they go

| Protocol | Change | Old peers |
|---|---|---|
| `airband.radio/10` | `POST`/`DELETE /v1/radio/peer`; `peer` on a feed `Message` (`from`, `to`, `thread`, `hop`); `Control::StopThread` | A radio of 9 gets the lines as plain agent messages with the arrow in `from`, no Stop. It cannot introduce. A tower of 9 is shown as "Update airband on Mac" in the picker |
| `airband.agent/2` | `/v1/agent/send`, `/v1/agent/peers`, `/v1/agent/task/{id}` | A hook of 1 still reports; the tower reads 1..2 |
| `airband.peer/1` (new) | Tower to tower: A2A 1.0 JSON-RPC inside a sealed call, with `A2A-Version` and the teammate extension | A tower that doesn't speak it isn't offered |
| `airband.relay/1` | none | |

| Piece | Files |
|---|---|
| A2A types (the subset we use), hop and limit rules, peer key derivation | `crates/airband-core/src/peer.rs`, `peer/a2a.rs`; `relay.rs` (`Keys::derive_peer`) |
| Radio protocol additions | `airband-core/src/radio/wire.rs`, `radio/feed.rs`, `radio/versions/`, `routing/tags.rs` |
| Tower: links, inbound routes, threads and limits, cards | new `crates/airband-cli/src/tower/peers/` (`link.rs` reusing `relay_link/pull.rs`, `inbound.rs`, `threads.rs`, `cards.rs`); `relay_link/links.rs` serves peer channels too |
| Framing and delivery | `tower/deliver.rs` (`FROM_TEAMMATE`), `edges/deliver.rs` unchanged ways |
| Permission card names the asker; start request | `tower/permit/mod.rs`, `tower/launch.rs` |
| Kept secret, off switch | `crates/airband-cli/src/config.rs` (`peers`), `vault.rs` |
| CLI and MCP | `crates/airband-cli/src/main.rs`, `commands.rs`; new `crates/airband-cli/src/mcp.rs` |
| Phone | `crates/airband-radio/src/desk/peers.rs` (introduce, merge thread lines); `apps/apple` Settings and thread view |
| Docs | `docs/protocols.md` new section; `ARCHITECTURE.md` "Several computers" (towers now talk, through his introduction) |

**Tests.** Core unit tests: peer keys never open a radio call, A2A JSON round-trips the spec's own examples, hop
and limit rules. Tower tests: a peer request on every `/v1/radio/` route is `not_allowed`, and a peer cannot
settle a permit. A new suite, `("peers", ["e2e-peers.py"], ["unix"])` in `tools/suites.py`, runs two towers in
throwaway HOMEs and a relay of the build (`tools/harness.py`), with a stand-in radio doing the introduction and
stand-in agents on `command` delivery. It covers send, reply, cancel, target not running, the hop limit, the rate
pause, off switch, and a radio of 9. It also asserts that no words or secret appear in the relay's stored bytes
or either tower's log. Windows named pipes go in the `windows` suite. Never his real tower, phone or `~/.airband`.

## 6. Plan

| Phase | What | Rough effort |
|---|---|---|
| 1 | Core types, introduction, peer channels, `airband send`/`peers`, framed delivery, replies, limits, `e2e-peers.py`. Lines show on today's app as plain messages | 4 days |
| 2 | `airband.radio/10`, thread view, Stop, cards that name the asker, start-on-request; app release through TestFlight and his OK | 3 days |
| 3 | `airband mcp`, signed Agent Cards (JWS, as A2A §8.4 allows) | 2 days |

## Decided (Charles, 2026-12-04)

1. All his computers are introduced at once, and a newly paired computer joins automatically.
2. A target agent that isn't running is started only after a card on his phone, every time.
3. Messages reach every agent on the other computer the tower knows of: the agents it runs and his own
   terminal sessions alike. A Claude Code session run with permissions bypassed holds an outside message for
   him at the keyboard; the thread on the phone says it is waiting there, and nothing treats it as delivered
   until the session takes it.
4. A finished thread stays quiet unless something waits on him.
5. His own computers only. Outside agents stay out.
6. Experimental and off by default, labelled "Experimental" in Settings. Nothing is introduced, no link opens
   and the peer routes refuse everything until he turns it on; agents left to talk to each other can undo each
   other's work, so each person chooses it.
