// Development only: with AIRBAND_DEV_SAMPLES=1 the chat of everyone also draws one line of each kind the demo has
// none of (a reply with every kind of formatting, short lines in their styles, an answered request for leave,
// links, pictures and a video, a file, a question that takes several answers, one an answer from here would not
// count for, a line between agents with the files it carried, the card for a secret file to another agent, his
// lines waiting, held and not delivered, and words held for two agents), with who is at work and what fetching
// each stands at, for a screenshot of each, as the Mac's `-airband.dev…` flags do. The lines are made here, not by
// the core: clicking them does nothing real.
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class DevSamples
{
    /// 1: a line of each kind; offline: no computer answering; noagents: paired, and no agent anywhere; archived: an
    /// agent's chat as if he had put it away; hidden: as if he had hid it, with two agents listed as hidden;
    /// computers, computers3: one other computer, or three, that each agent can move to (the demo has one computer).
    static readonly string? mode = Environment.GetEnvironmentVariable("AIRBAND_DEV_SAMPLES");
    static readonly bool on = mode == "1";
    static readonly ulong now = (ulong)DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();

    static ChatMessage Line(string id, string from, string text, int minutesAgo) => new(
        Seq: 0, Id: id, At: now - (ulong)minutesAgo * 60_000, From: from, His: false, Group: "demo shop", Team: "demo-shop", Room: "", To: [], ToAgents: [],
        NeedsYou: false, Fyi: false, Stalled: false, Marks: [], Text: text, Long: false, Queued: false, HeldThere: false, Seen: null, Options: [],
        Recommended: null, Multiple: false, Permission: false, Always: null, Pictures: [], Files: [], Links: [], Agent: "dev-" + id, Station: null, ComputerName: null,
        Open: false, Badge: "S1", Colour: 0, Read: null, OwnSession: false, AnswerApart: false, News: false, Sending: false, Peer: null,
        Writer: new ChatWho("dev-" + id, from, null, "S1", 0, null), Reader: null, Starts: Fold.Open, Call: null, Account: null);

    const string Formatted = "## Duplicate charges\n\nThe bug is fixed in `payments/webhook.ts`. **14 customers** were charged twice, and *none* ~~three~~ twice over.\n\n" +
        "- Found the retry that ran without checking the charge id\n- Added the check, with two tests\n  - one for a retry inside a minute\n- [x] All 63 payment tests pass\n- [ ] Refunds not sent yet\n\n" +
        "9. Refund the second charge\n10. Email each customer\n\n| Day | Customers | Amount |\n|:--|--:|--:|\n| 12 Nov | 9 | $801.00 |\n| 13 Nov | 5 | $445.00 |\n\n" +
        "> Refunds over $500 in a day need a second approver.\n\n```sh\nnpm test -- payments --reporter=dot --run-in-band --coverage --watch=false\n63 passed\n```\n\n---\n\nSend the refunds now? [See the run](https://example.com/run/1)";

    /// The files the sample line between agents carried, and the card for a secret file: as the core words them.
    public static DeskTransfer? Transfer(string id) => !on ? null : id switch
    {
        "dev-peer" => AirbandRadioMethods.TransferShown(new PeerTransfer(new PeerParty("Windows", "demo shop one"), new PeerParty("Mac mini", "demo site one"), 2,
            [new TransferFile("header-sizes.csv", 3_400, FileKind.File), new TransferFile("header.png", 182_000, FileKind.Picture)], false, false)),
        "dev-peer-secret" => AirbandRadioMethods.TransferShown(new PeerTransfer(new PeerParty("Mac mini", "demo site one"), new PeerParty("Windows", "demo shop one"), 2, [], true, false)),
        _ => null,
    };
    public static DeskSecretSend? SecretSend(string id) => on && id == "dev-secret"
        ? AirbandRadioMethods.SecretSendShown(new uniffi.airband_core.SecretSend("dev-approval",
            [new SecretFile("env", 412, "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"), new SecretFile("stripe-keys.json", 1_830, "3a7bd3e2360a3d29eea436fcfb7e44c735d117c42d1c1835420b6b9942dd4f1b")], true,
            new PeerParty("Windows", "demo shop one"), new PeerParty("Mac mini", "demo site one"), "the deploy there needs the Stripe keys", now + 10 * 60_000))
        : null;

    public static DeskView With(DeskView view)
    {
        if (mode == "offline") return view with { Feed = [], Sending = [], Takes = [], Online = false, Connecting = false, Opening = null };
        if (mode == "noagents") return view with { Feed = [], Sending = [], Takes = [], Online = true, Connecting = false, NoAgents = true, Opening = null, Working = [] };
        // archived: the chat of any one agent drawn as one he put away, with the way to bring it back in place of the box
        if (mode == "archived") return view.AgentMenu is { } menu ? view with { AgentMenu = menu with { Archived = true } } : view;
        // hidden: the same with Show
        if (mode == "hidden") return view.AgentMenu is { } shown ? view with { AgentMenu = shown with { Hidden = true, Items = [new DeskMenuItem.Show()] } } : view;
        if (!on || view.Focus.Room != null || view.Focus.Agent != null) return view;
        var lines = new List<ChatMessage>(view.Feed)
        {
            Line("dev-prose", "demo shop one", "Fixed the duplicate charges; 14 customers, refunds next.", 30) with { Long = true, Links = [new ChatLink("https://github.com/you/shop/pull/42", "Pull request", "arrow.triangle.pull", "Stop charging twice on a retry", "github.com"), new ChatLink("https://example.com/run/1", "", "", "", "example.com")] },
            Line("dev-unjudged", "demo site two", string.Concat(Enumerable.Repeat("The photos on the signup page are now served at the size they are shown, from the same folder as before. ", 5)), 28) with { Marks = [new LineMark.Unjudged()], Badge = "S2", Colour = 2 },
            Line("dev-media", "demo site two", "Here is the new header, and a clip of it loading.", 26) with { Badge = "S2", Colour = 2, Pictures = [new ChatPicture("dev-pic", 1024, 1024, Path.Combine(AppContext.BaseDirectory, "Assets", "airband-256.png"), null, null, null), new ChatPicture("dev-pic-2", 1024, 1024, Path.Combine(AppContext.BaseDirectory, "Assets", "airband-256.png"), null, null, null), new ChatPicture("dev-vid", 1280, 720, null, 14.5, null, new ChatVideo("dev-video", 2_400_000, null))], Files = [new ChatFile("signup-report.pdf", 184_000, null, "dev-file")] },
            // a short line in its styles, and one with marks that would make blocks, shown as written (ProseView.Line)
            Line("dev-marks", "demo shop two", "Moved the retry check into `payments/charge.ts`: **14 customers** were charged twice, *none* will be again, ~~three~~. [See the run](https://example.com/run/1)", 24) with { Badge = "S2", Colour = 0, Starts = Fold.Folded },
            Line("dev-noblocks", "demo shop two", "## Done\n- the payment tests pass\n```sh\nnpm test -- payments\n```", 23) with { Badge = "S2", Colour = 0, Starts = Fold.Folded },
            Line("dev-allowed", "demo shop one", "Wants to run `rm -rf build/cache`. Allowed on your phone.", 22) with { NeedsYou = true, Permission = true, Options = ["Allow", "Deny"], Starts = Fold.Folded },
            Line("dev-peer", "demo shop one", "Asked the site agent on the Mac mini for the new header sizes.", 20) with { Peer = new ChatPeer("dev-thread", [], null), Reader = new ChatWho("demo-site-1", "demo site one", "demo site", "S1", 1, null), Starts = Fold.Folded },
            Line("dev-several", "demo shop two", "Which of these should go in the release notes?", 12) with { NeedsYou = true, Open = true, Multiple = true, Options = ["Tax on totals", "Faster signup", "Merged accounts"], Recommended = 1, Badge = "S2", Colour = 0 },
            Line("dev-apart", "demo site one", "Run the database migration now?", 8) with { NeedsYou = true, Open = true, Options = ["Yes", "Later"], OwnSession = true, AnswerApart = true, Agent = "demo-site-1", Badge = "S1", Colour = 1 },
            Line("dev-leave", "demo shop one", "Run this command?\n\n" + string.Join("\n", Enumerable.Range(1, 18).Select(i => $"psql staging -c \"update orders set refunded = true where batch = {i}\"")), 7) with { NeedsYou = true, Open = true, Permission = true, Options = ["Allow", "Deny"] },
            Line("dev-peer-secret", "demo site one", "Here are the keys for the deploy.", 18) with { Peer = new ChatPeer("dev-thread", [], null), Reader = new ChatWho("demo-shop-1", "demo shop one", "demo shop", "S1", 0, null), Starts = Fold.Folded, Badge = "S1", Colour = 1 },
            Line("dev-secret", "demo shop one", "Wants to send 2 secret files (env, stripe-keys.json; 3 KB) to demo site one on Mac mini, because: the deploy there needs the Stripe keys. Allow?", 7) with { NeedsYou = true, Open = true, Permission = true, Options = ["Allow", "Deny"] },
            // requests to call a tool, drawn from the core's card for each: a message to another agent, and a
            // server's tool with many arguments, one of them huge
            Line("dev-call-peer", "demo shop one", "", 4) with { NeedsYou = true, Open = true, Permission = true, Options = ["Allow", "Deny"], Call = AirbandRadioMethods.CallCard("airband", "send_to_agent", "{\"to\":\"charles's Mac mini/airband three\",\"text\":\"Hi — can you run the UI tests on the Mac and tell me which fail?\"}") },
            Line("dev-call-tool", "demo site two", "", 3) with { NeedsYou = true, Open = true, Permission = true, Options = ["Allow", "Deny"], Badge = "S2", Colour = 2, Call = AirbandRadioMethods.CallCard("chrome-devtools", "evaluate_script", System.Text.Json.JsonSerializer.Serialize(new { function = "() => {\n" + new string('x', 20000) + "\n}", url = "https://example.com/signup", args = new[] { 1, 2 }, page = new { id = 3, reload = false }, timeout = 5000 })) },
            // a turn its usage limit ended, with his accounts a click away (AccountLink.cs)
            Line("dev-limit", "demo site one", "Its turn failed, and it has stopped. It hit its usage limit. It resets at 3pm.", 5) with { NeedsYou = true, Agent = "demo-site-1", Badge = "S1", Colour = 1, Starts = Fold.Folded, Account = AccountProblem.UsageLimit },
            Line("dev-queued", "you", "When you are done, update the changelog too.", 6) with { His = true, To = ["demo shop one"], ToAgents = ["demo-shop-1"], Queued = true, Agent = null },
            Line("dev-held", "you", "Use the staging database for this.", 5) with { His = true, To = ["demo site one"], ToAgents = ["demo-site-1"], HeldThere = true, Agent = null },
        };
        // each sample's head draws the badge it was given
        for (var i = 0; i < lines.Count; i++)
            if (lines[i].Id.StartsWith("dev-") && !lines[i].His) lines[i] = lines[i] with { Writer = lines[i].Writer with { Badge = lines[i].Badge, Colour = lines[i].Colour } };
        var whole = new Dictionary<string, DeskWhole>(view.Whole) { ["dev-prose"] = new DeskWhole.Here(Formatted) };
        var files = new Dictionary<string, DeskVideo>(view.Files) { ["dev-file"] = new DeskVideo.Loading(0.4) };
        var sending = new List<DeskOutgoing>(view.Sending)
        {
            new("dev-unsent", "Ship it to staging", Stage.Trying, "Ship it to staging", "Not delivered. airband can’t send messages to demo site two.", "demo-site-2", false, null, null, false, [], []),
        };
        var working = view.Working.Length > 0 ? view.Working : [new DeskWorker("demo-site-2", "demo site two", "S2", 2, "shrinking the photos", 2, false), new DeskWorker("demo-shop-1", "demo shop one", "S1", 0, "running the payment tests", 0, false)];
        // words read as for two agents he did not call on together: held, and he is asked, with "Send to all 2"
        var asking = view.Asking ?? new DeskAsk("Ship it and tell me when it is live", [new DeskChoice("demo-shop-1", "demo shop one", "S1", 0), new DeskChoice("demo-site-1", "demo site one", "S1", 1)], [], 2);
        return view with { Feed = lines.ToArray(), Whole = whole, Files = files, Sending = sending.ToArray(), Working = working, Asking = asking };
    }

    /// The list of agents: with mode hidden, the first two of the demo's listed as hidden too.
    public static DeskView Listed(DeskView view) =>
        mode == "hidden" ? view with { Hidden = [.. view.Rooms.SelectMany(r => r.Members).Take(2).Select(m => new DeskArchived(m.Id, m.Callsign, m.Badge))] } : view;

    /// The computers an agent can move to: with mode computers, one more than the core says; computers3, three.
    public static DeskComputer[] Computers(DeskMember agent) => mode switch
    {
        "computers" => [.. agent.MoveToComputers, new DeskComputer("dev-studio", "Studio", MachineShape.Studio, ComputerPicture.Studio)],
        "computers3" => [.. agent.MoveToComputers, new DeskComputer("dev-studio", "Studio", MachineShape.Studio, ComputerPicture.Studio), new DeskComputer("dev-mini", "Mac mini", MachineShape.Mini, ComputerPicture.Mini), new DeskComputer("dev-pc", "Desktop PC", MachineShape.Unknown, ComputerPicture.Pc)],
        _ => agent.MoveToComputers,
    };

    /// AIRBAND_DEV_ACCOUNTS=1 (or 2, for two computers): pretend accounts, for a picture of the accounts page, as the
    /// Mac's `-airband.devAccounts`. Nothing otherwise.
    public static StationAccounts[]? Accounts()
    {
        if (!int.TryParse(Environment.GetEnvironmentVariable("AIRBAND_DEV_ACCOUNTS"), out var count) || count < 1) return null;
        var soon = now + 3 * 3_600_000UL;
        var later = now + 4 * 86_400_000UL;
        AccountLimit[] Limits(double day, double week) => [new("5 hours", day, soon), new("week", week, later)];
        AccountEntry Entry(string id, string harness, string label, bool live, AccountLimit[] limits) => new(id, harness, label, new AccountWho.Known(), live, limits, null, null);
        return [.. new[] { ("demo-mini", "Mac mini"), ("demo-laptop", "MacBook Air") }.Take(count).Select((c, i) => new StationAccounts(c.Item1, c.Item2,
        [
            Entry("work", "claude-code", "work@example.com", i == 0, Limits(0.42, 0.81)),
            Entry("home", "claude-code", "home@example.com", i != 0, Limits(0.08, 1)),
            Entry("codex", "codex", "home@example.com", true, Limits(0.15, 0.3)),
        ], null, 0))];
    }
}
