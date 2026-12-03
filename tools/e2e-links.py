#!/usr/bin/env python3
"""End to end, for the things an agent makes that live at a web address (a pull request, a published page).

    CARGO_TARGET_DIR=target/stand-ins cargo build --release -p airband-cli --features airband-cli/stand-ins && CARGO_TARGET_DIR=target/stand-ins tools/e2e-links.py
                                                         a few seconds, no model, no network

A real tower in a throwaway home. A Claude Code session is played to it through `airband hook claude-code`,
with hook payloads and transcript lines taken from the adapter's own fixtures (captured from real sessions;
harness.ClaudeCodeShapes), changed only in what each check is about. Checked: a pull request the session opened
and a page it published are cards, from Claude Code's own records and nothing else; an address no tool said
anything about is a plain link by its site, however it reads; each is reported once; and it is all kept when the
tower starts again.
"""
import json, os, subprocess
import wire
from harness import ClaudeCodeShapes, Suite, until

wire.require_stand_ins()
PULL_REQUEST, ARTIFACT = "pull-request", "claude-artifact"  # the catalogue's link rows (catalog/links), by id

with Suite("links") as s:
    shop = s.folder("code", "shop")
    tower = s.tower()
    tower.env.pop("AIRBAND_INTERNAL", None)  # as on his computer: the hooks are an outside tool's
    tower.start()
    shapes = ClaudeCodeShapes()
    # a test tower is on no network of his: with lan off and no private network, a radio is told no address of it
    s.check("a test tower is served at this computer's own address alone", tower.feed().get("direct", []) == [], tower.feed().get("direct"))

    def report(agent, *words):
        r = subprocess.run([wire.BIN, "report", "--id", agent, "--harness", "claude-code", "--cwd", shop, *words], env=tower.env, capture_output=True, text=True)
        s.must(f"`airband report {words[0]}` is taken", r.returncode == 0, r.stderr[-200:])

    def hook(payload):
        r = subprocess.run([wire.BIN, "hook", "claude-code"], input=json.dumps(payload), env=dict(tower.env, AIRBAND_INCLUDE_HEADLESS="1"), capture_output=True, text=True)
        s.must(f"the {payload['hook_event_name']} hook is taken", r.returncode == 0, r.stderr[-200:])

    def newer(before):
        """The first message in the chat that is not one of `before` (ids), or None: what was said next. The
        chat shows an address as words of its own, so a message is found by its id, never by its text."""
        return next((m for m in tower.messages() if m["id"] not in before), None)

    def links_of(message):
        m = message()
        return {l["address"]: l for l in m.get("links", [])} if m else {}

    pull, page, plain, unsaid = "https://github.com/acme/shop/pull/12", "https://claude.ai/artifact/linkscheck123", "https://docs.example.com/retries?x=1", "https://github.com/acme/shop/pull/99"
    transcript = os.path.join(s.work, "transcript.jsonl")
    base = {"session_id": "0a25b62f-4e7b-428f-a854-073b3dd9fe98", "cwd": shop, "transcript_path": transcript}

    def wrote(entry):
        with open(transcript, "a") as f:
            f.write(json.dumps(entry) + "\n")

    def stop(words):
        """The session ends its turn saying `words`: how to find that message in the chat."""
        before = {m["id"] for m in tower.messages()}
        hook(shapes.hook("Stop", **base, last_assistant_message=words))
        s.must("what it said is in the chat", until(lambda: newer(before), 20))
        found = newer(before)["id"]
        return lambda: next((m for m in tower.messages() if m["id"] == found), None)

    with s.section("A Claude Code session opens a pull request and publishes a page"):
        before = shapes.record("pr-link", prNumber=3, prUrl="https://github.com/acme/shop/pull/3", prRepository="acme/shop")
        before.pop("sessionId", None)
        wrote(before)  # from before anyone was watching
        hook(shapes.hook("SessionStart", **base, source="startup"))
        hook(shapes.hook("UserPromptSubmit", **base, prompt="fix the duplicate charges"))
        # as Claude Code writes them: the pull request into its transcript (twice, as it does), the page as its tool's answer
        for _ in range(2):
            wrote(shapes.record("pr-link", prNumber=12, prUrl=pull, prRepository="acme/shop", sessionId=base["session_id"]))
        artifact = shapes.hook("PostToolUse", "Artifact", **base)
        artifact["tool_input"] = {**artifact["tool_input"], "file_path": os.path.join(shop, "plan.html")}
        artifact["tool_response"] = {**artifact["tool_response"], "url": page, "path": os.path.join(shop, "plan.html"), "title": "Refund plan"}
        hook(artifact)
        up = stop(f"The fix is up for review. Background: {plain}. See also {unsaid}. The plan is published.")
        cards = until(lambda: (lambda l: l if len(l) == 4 else None)(links_of(up)), 20) or links_of(up)
        card = lambda address: cards.get(address, {})
        s.check("the pull request it opened is a card, though it did not write the address out", (card(pull).get("kind"), card(pull).get("title")) == (PULL_REQUEST, "acme/shop #12"), cards)
        s.check("the page it published is a card with the title its tool gave", (card(page).get("kind"), card(page).get("title")) == (ARTIFACT, "Refund plan"), card(page))
        s.check("an address no tool said anything about is a plain link by its site", (card(plain).get("kind"), card(plain).get("host"), card(plain).get("title")) == (None, "docs.example.com", None), card(plain))
        s.check("so is one that reads like a pull request", (card(unsaid).get("kind"), card(unsaid).get("host")) == (None, "github.com"), card(unsaid))
        s.check("a pull request from before the tower was watching is not shown", "https://github.com/acme/shop/pull/3" not in cards)

    with s.section("Each is reported once"):
        hook(shapes.hook("UserPromptSubmit", **base, prompt="thanks"))
        glad = stop("Glad to help with that.")
        s.check("the next thing it says has no cards", links_of(glad) == {}, links_of(glad))
        hook(shapes.hook("UserPromptSubmit", **base, prompt="where is it"))
        again = stop(f"Again, it is at {pull} for you.")
        cards = until(lambda: links_of(again), 10) or {}
        s.check("when it writes the address out later, that is the same card", (cards.get(pull, {}).get("kind"), cards.get(pull, {}).get("title")) == (PULL_REQUEST, "acme/shop #12"), cards)

    with s.section("Any tool can say what it made"):
        report("b1", "made", "https://preview.example.com/build/7", "Checkout preview")
        before = {m["id"] for m in tower.messages()}
        report("b1", "said", "The preview is ready.")
        s.must("what it said is in the chat", until(lambda: newer(before), 10))
        preview_said = newer(before)["id"]
        cards = until(lambda: links_of(lambda: next((m for m in tower.messages() if m["id"] == preview_said), None)), 10) or {}
        preview = cards.get("https://preview.example.com/build/7", {})
        s.check("a thing reported with `airband report made` is shown by the title given", (preview.get("title"), preview.get("kind")) == ("Checkout preview", None), cards)

    with s.section("It is kept when the tower starts again"):
        tower.restart()
        kept = until(lambda: links_of(up), 20) or {}
        s.check("the cards are as they were", (kept.get(page, {}).get("title"), kept.get(pull, {}).get("kind")) == ("Refund plan", PULL_REQUEST), kept)
