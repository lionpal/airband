// One line of the chat, each kind drawn its own way, as the Mac's Messages.swift draws it: something an agent
// reported, a question waiting on him (or answered), and something he said. A click on an agent's line picks it:
// what he types next answers it. A line between agents on two of his computers opens their whole conversation.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

/// What he turned on a line, kept here so a line drawn again keeps it: opened all of it, or opened a long command.
static class LineState
{
    /// Lines opened to all of what they wrote (an agent's), or to all of his words (his).
    public static readonly HashSet<string> Whole = [];
    /// Requests for leave whose long command he opened.
    public static readonly HashSet<string> Command = [];
    /// He turned one: the chat is drawn again.
    public static event Action? Changed;
    /// Whether a line shows all it said: every line does with "Show whole messages" on (Settings), and a line he
    /// turned is the other way round from that.
    public static bool Shown(string id) => ShowWhole.On != Whole.Contains(id);
    /// An agent's line he opened or folded himself: that stands, however it would start, as long as the app runs.
    static readonly Dictionary<string, bool> Chosen = [];
    /// Whether a line shows all it said: his own choice for it, else how the core says it starts, else whether he
    /// reads everything. His own lines as `Shown`.
    public static bool Opens(ChatMessage m) => m.His ? Shown(m.Id) : Chosen.TryGetValue(m.Id, out var chosen) ? chosen : m.Starts == Fold.Open || ShowWhole.On;
    /// He opened or folded an agent's line.
    public static void Choose(ChatMessage m, bool open)
    {
        Chosen[m.Id] = open;
        Changed?.Invoke();
    }
    public static void Toggle(HashSet<string> set, string id)
    {
        if (!set.Remove(id)) set.Add(id);
        Changed?.Invoke();
    }
}

static class MessageCard
{
    /// What the line shows, said as text: drawn again only when this changes.
    public static string Shape(ChatMessage m, DeskView view, bool picked, DeskLatest? latest, bool follows)
    {
        view.Whole.TryGetValue(m.Id, out var whole);
        var files = string.Join("\u0002", m.Files.Select(f => f.Name + f.Sent + (f.Id is { } id && view.Files.TryGetValue(id, out var s) ? s : null)));
        var opened = view.Opening is { State: OpeningState.Here } o && o.Message == m.Id;
        // an answer from here that would not count shows how taking the agent over stands
        var taking = m.AnswerApart && m.Agent is { } a ? view.Rooms.SelectMany(r => r.Members).FirstOrDefault(x => x.Id == a)?.TakingOver : null;
        return string.Join("\u0001", m.Text, m.Open, m.Queued, m.HeldThere, m.Seen, m.Sending, m.Stalled, m.Long, m.From, m.ComputerName, m.Badge, m.Colour,
            string.Join("\u0002", m.Options), m.Recommended, m.Permission, m.Multiple, m.NeedsYou, string.Join("\u0002", m.To), m.AnswerApart, taking, m.Peer?.Thread,
            string.Join("\u0002", m.Pictures.Select(p => p.Id + p.OnPhone + p.Sent + p.Video?.Id)), files,
            string.Join("\u0002", m.Links.Select(l => l.Address + l.Title + l.Kind)), whole, picked, latest?.ReadAt, latest?.Sending, follows, opened,
            LineState.Opens(m), LineState.Command.Contains(m.Id), LineHead.Shape(m), m.Starts, string.Join("\u0002", m.Marks.Select(AirbandRadioMethods.MarkWords)), CallCard.Shape(m), m.Account);
    }

    public static FrameworkElement Build(Radio radio, ChatMessage m, DeskView view, bool picked, DeskLatest? latest, bool follows)
    {
        // a question once answered is a line like any other: no card, and a click picks its agent
        var line = m.His ? Mine(radio, m, latest, follows) : m.NeedsYou && m.Open ? Question(radio, m, view, picked) : Report(radio, m, view, picked);
        // the message he opened from its notification
        if (view.Opening is { State: OpeningState.Here } o && o.Message == m.Id)
            return new Border { Child = line, Background = Palette.Brush(Palette.Ink, 0.08), CornerRadius = new CornerRadius(18), Padding = new Thickness(0, 6, 0, 6) };
        return line;
    }

    /// Who said a line, as the small line above it (LineHead.cs), with a mark for each thing true of it beside its
    /// words. A click shows only that agent; on a line between agents, their whole conversation. A line between
    /// agents names both: each name opens that agent's own chat, and the arrow between them the conversation.
    static FrameworkElement Speaker(Radio radio, ChatMessage m)
    {
        if (m.Peer is { } between && m.Reader is { } reader)
        {
            var ends = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            ends.Children.Add(End(radio, m, m.Writer, between));
            var arrow = new Button { Content = LineHead.Arrow(), Padding = new Thickness(2), Background = Palette.Clear, BorderThickness = new Thickness(0), VerticalAlignment = VerticalAlignment.Center };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(arrow, Radio.Feed.SeeConversation);
            ToolTipService.SetToolTip(arrow, Radio.Feed.SeeConversation);
            arrow.Click += (_, _) => radio.OpenThread(between.Thread);
            ends.Children.Add(arrow);
            ends.Children.Add(End(radio, m, reader, between));
            foreach (var mark in m.Marks) ends.Children.Add(Mark(mark));
            return ends;
        }
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 7 };
        row.Children.Add(LineHead.Of(radio, m));
        foreach (var mark in m.Marks) row.Children.Add(Mark(mark));
        var button = new Button { Content = row, Padding = new Thickness(0), Background = Palette.Clear, BorderThickness = new Thickness(0), HorizontalAlignment = HorizontalAlignment.Left };
        ToolTipService.SetToolTip(button, Marks.Time(m.At));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, $"{LineHead.Spoken(radio, m)}. {(m.Peer != null ? Radio.Feed.SeeConversation : Radio.Feed.ShowOnlyAgent)}");
        button.Click += (_, _) =>
        {
            if (m.Peer is { } peer) radio.OpenThread(peer.Thread);
            else if (m.Agent is { } agent) { radio.Look(radio.Member(agent)?.team.Id, agent); GridShown.On = false; }
        };
        return button;
    }

    /// One end of a line between agents: its agent's chat, or the conversation when the agent is not known here.
    static Button End(Radio radio, ChatMessage m, ChatWho who, ChatPeer between)
    {
        var button = new Button { Content = LineHead.Who(radio, who), Padding = new Thickness(0), Background = Palette.Clear, BorderThickness = new Thickness(0) };
        ToolTipService.SetToolTip(button, Marks.Time(m.At));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, $"{LineHead.Spoken(radio, who)}. {Radio.Feed.ShowOnlyAgent}");
        button.Click += (_, _) =>
        {
            if (who.Agent is { } agent && radio.Member(agent) is { } known) { radio.Look(known.team.Id, agent); GridShown.On = false; }
            else if (who.Agent is { } worker && radio.View?.Workers.Any(w => w.Id == worker) == true) { radio.Look(null, worker); GridShown.On = false; }
            else radio.OpenThread(between.Thread);
        };
        return button;
    }

    static FontIcon Mark(LineMark mark)
    {
        var sign = new FontIcon { Glyph = Glyph(mark), FontSize = 11, Foreground = Palette.Brush(Palette.Dim), VerticalAlignment = VerticalAlignment.Center };
        var words = AirbandRadioMethods.MarkWords(mark);
        ToolTipService.SetToolTip(sign, words);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(sign, words);
        return sign;
    }

    /// The mark a line carries for each thing true of it: as the agent wrote it, or not read aloud.
    static string Glyph(LineMark mark) => mark is LineMark.Unjudged ? "" : "";

    /// What a right-click on something an agent said offers: its words to copy, under what its marks say.
    static MenuFlyout LineMenu(Radio radio, ChatMessage m)
    {
        var menu = new MenuFlyout();
        if (m.Marks.Length > 0)
            menu.Items.Add(new MenuFlyoutItem { Text = string.Join(" ", m.Marks.Select(AirbandRadioMethods.MarkWords)), IsEnabled = false });
        var copy = new MenuFlyoutItem { Text = Radio.Feed.Copy, Icon = new FontIcon { Glyph = "" } };
        copy.Click += (_, _) => Copy(radio.Whole(m));
        menu.Items.Add(copy);
        return menu;
    }

    public static void Copy(string text)
    {
        var data = new Windows.ApplicationModel.DataTransfer.DataPackage();
        data.SetText(text);
        Windows.ApplicationModel.DataTransfer.Clipboard.SetContent(data);
    }

    /// Was this click on a button, a link or the like inside `until`, and not on the line itself?
    static bool OnControl(object source, DependencyObject until)
    {
        for (var at = source as DependencyObject; at != null && at != until; at = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetParent(at))
            if (at is ButtonBase or TextBox) return true;
        return false;
    }

    /// Something an agent reported: who, its words, and what came with them. A click picks it, so what he says next
    /// answers it, and nothing else: it does not change size under his pointer. Seeing all of what it wrote is the
    /// small button beside it.
    static FrameworkElement Report(Radio radio, ChatMessage m, DeskView view, bool picked)
    {
        var words = Radio.Feed;
        var whole = LineState.Opens(m);
        var cut = AirbandRadioMethods.FeedCut(m) && !whole;
        view.Whole.TryGetValue(m.Id, out var fetched);
        var column = new StackPanel { Spacing = 5, Padding = new Thickness(6, 0, 6, 0) };
        column.Children.Add(Speaker(radio, m));

        var body = new Grid { ColumnSpacing = 6 };
        body.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        body.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        FrameworkElement text = whole ? ProseView.Blocks(Radio.Whole(m, view), 16, Palette.Soft) : ProseView.Line(m.Text, 16, Palette.Soft, cut ? 5 : 0);
        // written again: the old words fade out as the new come in (Rewritten.cs)
        text = Rewritten.Words(m.Id, whole ? "" : m.Text, text, was => ProseView.Line(was, 16, Palette.Soft, cut ? 5 : 0));
        // a call it asked to make is drawn as the call itself (CallCard.cs), with all of it on the card
        body.Children.Add(m.Call is { } call ? CallCard.Build(radio, m, call, false) : text);
        if (m.Call == null && (m.Long || AirbandRadioMethods.FeedCut(m)))
        {
            // while all of it is on its way, the button says so in its own place
            object mark = whole && fetched is DeskWhole.Loading
                ? new ProgressRing { Width = 14, Height = 14, IsActive = true, Foreground = Palette.Brush(Palette.Quiet) }
                : new FontIcon { Glyph = whole ? "\uE73F" : "\uE740", FontSize = 12, Foreground = Palette.Brush(Palette.Quiet) };
            var more = new Button { Content = mark, Width = 30, Height = 30, Padding = new Thickness(0), CornerRadius = new CornerRadius(15), Background = Palette.Brush(Palette.Field), BorderThickness = new Thickness(0), VerticalAlignment = VerticalAlignment.Bottom };
            var name = whole ? words.ShowShort : words.ShowEverything;
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(more, name);
            ToolTipService.SetToolTip(more, whole ? Radio.Wording.ShowLess : Radio.Wording.ShowAll);
            more.Click += (_, _) =>
            {
                if (!whole) radio.LoadFull(m);
                LineState.Choose(m, !whole);
            };
            Grid.SetColumn(more, 1);
            body.Children.Add(more);
        }
        column.Children.Add(body);
        // a failure that is the account's: his accounts a click away (AccountLink.cs)
        if (AccountLink.Of(radio, m) is { } fix) column.Children.Add(fix);
        // all of it could not be had: why, and another try
        if (whole && fetched is DeskWhole.Failed failed)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
            row.Children.Add(new TextBlock { Text = $"{words.WholeFailed} {failed.Why}", FontSize = 13, Foreground = Palette.Brush(Palette.Ask), TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center });
            var again = new HyperlinkButton { Content = words.TryAgain, Padding = new Thickness(0) };
            again.Click += (_, _) => radio.LoadFull(m);
            row.Children.Add(again);
            column.Children.Add(row);
        }
        // a line between agents that carried files: who sent what to whom (PeerFiles.cs)
        PeerFiles.AddTransfer(radio, m, column);
        if (m.Pictures.Length > 0) { var strip = Pictures.Strip(radio, m, 150); strip.Margin = new Thickness(0, 3, 0, 0); column.Children.Add(strip); }
        if (m.Files.Length > 0) column.Children.Add(Pictures.AgentFiles(radio, m, view));
        if (m.Links.Length > 0) column.Children.Add(Pictures.Links(m));

        // picked: a card drawn round it, reaching past its edges, so nothing in it moves when it is picked or let go
        var card = new Border { Child = column, Padding = new Thickness(4, 8, 4, 8), CornerRadius = new CornerRadius(16), Background = picked ? Palette.Brush(Palette.Card) : Palette.Clear, Margin = new Thickness(0, 3, 48, 3) };
        card.ContextFlyout = LineMenu(radio, m);
        // read aloud, and answer aloud (ReadAloud.cs)
        ReadAloud.Offer(radio, m, card);
        card.Tapped += (_, e) =>
        {
            if (OnControl(e.OriginalSource, card)) return;
            if (m.Peer is { } peer) radio.OpenThread(peer.Thread);
            else radio.Pick(picked ? null : m.Id);
        };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetHelpText(card, m.Peer != null ? Radio.Feed.SeeConversation : picked ? "Stop answering this one" : "Answer this chat: what you type next goes to it");
        return card;
    }

    /// A question. While it is open it has an amber edge and its answers as buttons; once answered it folds down to
    /// the question alone, and a click on it shows what was behind it. A click on an open one picks it: what he
    /// types next is its answer. The buttons in the corner show what was behind it, and let it go unanswered.
    static FrameworkElement Question(Radio radio, ChatMessage m, DeskView view, bool picked)
    {
        var words = Radio.Feed;
        var size = m.Open ? 18 : 16;
        // folded, as the core says it starts once settled: a request for leave, or a long one, cut to its first lines
        var settled = m.Starts == Fold.Folded && (m.Permission || m.Long);
        var column = new StackPanel { Spacing = m.Open ? 12 : 6 };
        column.Children.Add(Speaker(radio, m));

        var text = Prose.Block(m.Text, size, settled ? 5 : 0, m.Open ? Palette.Ink : Palette.Soft);
        text.FontWeight = m.Open ? FontWeights.SemiBold : FontWeights.Normal;
        text.Margin = new Thickness(0, 0, m.Open ? 72 : 0, 0);
        // a request for leave whose command is very tall is cut to a height until he opens it
        const double cap = 200;
        var opened = LineState.Command.Contains(m.Id);
        var holder = new Grid();
        // written again: the old words fade out as the new come in (Rewritten.cs)
        holder.Children.Add(Rewritten.Words(m.Id, m.Text, text, was =>
        {
            var old = Prose.Block(was, size, settled ? 3 : 0, m.Open ? Palette.Ink : Palette.Soft);
            old.FontWeight = text.FontWeight;
            old.Margin = text.Margin;
            return old;
        }));
        // cut: it fades out at the foot, with the way to see the rest under it, so nothing is hidden unsaid
        var fade = new Microsoft.UI.Xaml.Shapes.Rectangle { Height = 56, VerticalAlignment = VerticalAlignment.Bottom, IsHitTestVisible = false, Visibility = Visibility.Collapsed, Fill = Fade(Palette.Card) };
        holder.Children.Add(fade);
        // a call it asks to make is drawn as the call itself (CallCard.cs), in place of its words
        column.Children.Add(m.Call is { } call ? CallCard.Build(radio, m, call, m.Open) : holder);
        var toggle = new HyperlinkButton { Padding = new Thickness(0), Visibility = Visibility.Collapsed, FontSize = 13 };
        toggle.Content = opened ? Radio.Wording.ShowLess : Radio.Wording.ShowAll;
        toggle.Click += (_, _) => LineState.Toggle(LineState.Command, m.Id);
        column.Children.Add(toggle);
        // a failure that is the account's: his accounts a click away (AccountLink.cs)
        if (AccountLink.Of(radio, m) is { } fix) column.Children.Add(fix);
        var tall = false;
        if (m.Permission && m.Open)
            text.SizeChanged += (_, e) =>
            {
                if (tall || e.NewSize.Height <= cap + 40) return;
                tall = true;
                toggle.Visibility = Visibility.Visible;
                if (opened) return;
                holder.MaxHeight = cap;
                fade.Visibility = Visibility.Visible;
            };

        // the card for a secret file to another agent: what it names (PeerFiles.cs)
        PeerFiles.AddSecret(radio, m, column);
        if (m.Pictures.Length > 0) column.Children.Add(Pictures.Strip(radio, m, m.Open ? 150 : 96));
        if (m.Files.Length > 0) column.Children.Add(Pictures.AgentFiles(radio, m, view));
        if (m.Links.Length > 0) column.Children.Add(Pictures.Links(m));
        if (m.Open) column.Children.Add(Answers.Full(radio, m, view));

        var inside = new Grid();
        inside.Children.Add(column);
        if (m.Open)
        {
            // more about it, and to its right the way to let it go unanswered
            var corner = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, -6, -8, 0) };
            corner.Children.Add(Round("\uE740", words.AboutQuestion, () => Context.Open(radio, m, inside.XamlRoot)));
            corner.Children.Add(Round("", words.IgnoreQuestion, () => radio.Dismiss(m)));
            inside.Children.Add(corner);
        }

        var card = new Border
        {
            Child = inside,
            Padding = new Thickness(16, 14, 16, m.Open ? 14 : 12),
            CornerRadius = new CornerRadius(24),
            Background = Palette.Brush(Palette.Card),
            // waiting on him: an amber edge. Picked: a white one, and what he types next is its answer
            BorderBrush = picked ? Palette.Brush(Palette.Ink) : Palette.Brush(Palette.Ask, 0.45),
            BorderThickness = new Thickness(picked ? 2 : m.Open ? 1 : 0),
            Margin = new Thickness(0, 7, 0, 7),
        };
        card.ContextFlyout = LineMenu(radio, m);
        // read aloud, and answer aloud (ReadAloud.cs)
        ReadAloud.Offer(radio, m, card);
        card.Tapped += (_, e) =>
        {
            if (OnControl(e.OriginalSource, card)) return;
            // a long command opens and closes under his pointer; Allow and Deny are buttons of their own below
            if (m.Permission && m.Open && tall) LineState.Toggle(LineState.Command, m.Id);
            else if (m.Open) radio.Pick(picked ? null : m.Id);
            else Context.Open(radio, m, card.XamlRoot);
        };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetHelpText(card, m.Open ? (picked ? "Stop answering this one" : "Answer this one: what you type next goes to it") : "Show what was behind this question");
        return card;
    }

    /// From nothing at the top to `colour` at the foot: over the end of something cut to a height.
    static Microsoft.UI.Xaml.Media.LinearGradientBrush Fade(Windows.UI.Color colour)
    {
        var brush = new Microsoft.UI.Xaml.Media.LinearGradientBrush { StartPoint = new Windows.Foundation.Point(0, 0), EndPoint = new Windows.Foundation.Point(0, 1) };
        brush.GradientStops.Add(new Microsoft.UI.Xaml.Media.GradientStop { Color = Windows.UI.Color.FromArgb(0, colour.R, colour.G, colour.B), Offset = 0 });
        brush.GradientStops.Add(new Microsoft.UI.Xaml.Media.GradientStop { Color = colour, Offset = 1 });
        return brush;
    }

    static Button Round(string glyph, string name, Action act)
    {
        var b = new Button
        {
            Content = new FontIcon { Glyph = glyph, FontSize = 12, Foreground = Palette.Brush(Palette.Soft) },
            Width = 28, Height = 28, Padding = new Thickness(0), CornerRadius = new CornerRadius(14),
            Background = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(0), Margin = new Thickness(5, 8, 5, 8),
        };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(b, name);
        ToolTipService.SetToolTip(b, name);
        b.Click += (_, _) => act();
        return b;
    }

    /// Something he said: on the right, with who it went to, and where it stands.
    static FrameworkElement Mine(Radio radio, ChatMessage m, DeskLatest? latest, bool follows)
    {
        var words = Radio.Feed;
        var column = new StackPanel { HorizontalAlignment = HorizontalAlignment.Right, MaxWidth = 600, Margin = new Thickness(50, follows ? -5 : 7, 4, 7), Spacing = 3 };
        if (follows) { }
        else if (m.To.Length == 0 && m.Sending)
        {
            // on its way, with his computer to say whom it is for: the room the line takes once it does
            column.Children.Add(new Border { Height = 26 });
        }
        else if (m.To.Length > 0)
        {
            var to = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 5, MinHeight = 26 };
            to.Children.Add(new TextBlock { Text = words.To, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet), VerticalAlignment = VerticalAlignment.Center });
            // to one agent the core knows: drawn as every head draws an agent
            if (m.Reader is { } reader) to.Children.Add(LineHead.Who(radio, reader, 12, 16));
            else
            {
                if (m.Badge.Length > 0) to.Children.Add(Marks.Badge(m.Badge, m.Colour, 16));
                to.Children.Add(new TextBlock { Text = string.Join(", ", m.To), FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet), VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis });
            }
            // a click shows only that agent, so what he says next goes to it
            var button = new Button { Content = to, Padding = new Thickness(0), Background = Palette.Clear, BorderThickness = new Thickness(0), HorizontalAlignment = HorizontalAlignment.Right };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, $"To {(m.Reader is { } r ? LineHead.Spoken(radio, r) : string.Join(", ", m.To))}. {words.ShowOnlyAgent}");
            button.Click += (_, _) =>
            {
                if (m.ToAgents.Length != 1) return;
                radio.Look(radio.Member(m.ToAgents[0])?.team.Id, m.ToAgents[0]);
                GridShown.On = false;
            };
            column.Children.Add(button);
        }
        if (m.Queued)
        {
            // it waits until the agent stops what it is doing: until then he can take it back
            var back = new HyperlinkButton { Padding = new Thickness(0), MinHeight = 28, HorizontalAlignment = HorizontalAlignment.Right };
            var label = new TextBlock { FontSize = 12, FontWeight = FontWeights.SemiBold };
            label.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = Radio.Wording.WaitingTurn, Foreground = Palette.Brush(Palette.Quiet) });
            label.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = " · " + Radio.Wording.TakeBack, Foreground = Palette.Brush(Palette.Soft) });
            back.Content = label;
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(back, $"{Radio.Wording.WaitingTurn}. {Radio.Wording.TakeBack}.");
            back.Click += (_, _) => radio.Unsend(m);
            column.Children.Add(back);
        }
        // the agent's tool holds it on his computer until he lets it in there
        if (m.HeldThere) column.Children.Add(new TextBlock { Text = Radio.Wording.HeldThere, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet), HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 6, 0, 6) });

        // one upright picture (a screenshot) stands to the left of his words; anything else he attached sits over them
        var beside = m.Pictures.Length == 1 && m.Pictures[0].Height > m.Pictures[0].Width;
        // a grid, not a row: a row lets his words run on as wide as they like, past the edge, where a grid's last
        // column has only the width left and they wrap in it
        var row = new Grid { ColumnSpacing = 8, HorizontalAlignment = HorizontalAlignment.Right };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        if (beside) row.Children.Add(Pictures.Strip(radio, m, 104, still: true));
        var stack = new StackPanel { Spacing = 6 };
        Grid.SetColumn(stack, 1);
        if (m.Pictures.Length > 0 && !beside) stack.Children.Add(Pictures.Strip(radio, m, 120, still: true));
        if (m.Files.Length > 0) stack.Children.Add(Pictures.SentFiles(m.Files));
        var whole = LineState.Shown(m.Id);
        var said = new StackPanel { Spacing = 4 };
        var text = new TextBlock { Text = whole ? radio.Whole(m) : m.Text, FontSize = 16, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Ground), TextWrapping = TextWrapping.Wrap, MaxLines = whole ? 0 : 5, TextTrimming = TextTrimming.CharacterEllipsis, IsTextSelectionEnabled = true };
        said.Children.Add(text);
        var chevron = new FontIcon { Glyph = whole ? "\uE73F" : "\uE740", FontSize = 12, Foreground = Palette.Brush(Palette.Ground, 0.45), HorizontalAlignment = HorizontalAlignment.Right, Visibility = m.Long || whole ? Visibility.Visible : Visibility.Collapsed };
        said.Children.Add(chevron);
        // the same words with no limit would take more than the lines shown
        text.IsTextTrimmedChanged += (_, _) => { if (text.IsTextTrimmed) chevron.Visibility = Visibility.Visible; };
        var bubble = new Border
        {
            Child = said,
            Padding = new Thickness(14, 9, 14, 9),
            Background = Palette.Brush(Palette.Ink),
            CornerRadius = new CornerRadius(18, 18, 6, 18),
            HorizontalAlignment = HorizontalAlignment.Right,
            Opacity = m.Queued || m.HeldThere ? 0.6 : 1,
        };
        bubble.Tapped += (_, _) =>
        {
            if (chevron.Visibility != Visibility.Visible) return;
            // what the chat carries of a very long one is its opening: the rest is fetched when he opens it
            if (!whole && m.Long) radio.LoadFull(m);
            LineState.Toggle(LineState.Whole, m.Id);
        };
        // copy it, or send the same words to someone else
        var menu = new MenuFlyout();
        var copy = new MenuFlyoutItem { Text = words.Copy, Icon = new FontIcon { Glyph = "" } };
        copy.Click += (_, _) => Copy(radio.Whole(m));
        menu.Items.Add(copy);
        var others = new MenuFlyoutSubItem { Text = words.SendToSomeoneElse, Icon = new FontIcon { Glyph = "" } };
        menu.Items.Add(others);
        menu.Opening += (_, _) =>
        {
            others.Items.Clear();
            foreach (var agent in radio.Agents)
            {
                var item = new MenuFlyoutItem { Text = agent.Callsign };
                var who = agent;
                item.Click += (_, _) => radio.Resend(m, who);
                others.Items.Add(item);
            }
        };
        bubble.ContextFlyout = menu;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(bubble, $"You, to {string.Join(", ", m.To)}: {m.Text}");
        stack.Children.Add(bubble);
        row.Children.Add(stack);
        column.Children.Add(row);

        // on its way, got there, and read by the agent: one line of the same height throughout
        if (latest != null)
        {
            var state = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, Height = 14, HorizontalAlignment = HorizontalAlignment.Right };
            var colour = latest.ReadAt != null ? Palette.Brush(Palette.Signal, 0.85) : Palette.Brush(Palette.Dim);
            if (latest.Sending) state.Children.Add(new TextBlock { Text = Radio.Wording.Sending, FontSize = 11, FontWeight = FontWeights.Medium, Foreground = colour });
            else
            {
                state.Children.Add(new FontIcon { Glyph = latest.ReadAt != null ? "" : "", FontSize = 10, Foreground = colour });
                state.Children.Add(new TextBlock { Text = latest.ReadAt is { } read ? $"{Radio.Wording.ReadAt} {DateTimeOffset.FromUnixTimeMilliseconds((long)read).ToLocalTime():t}" : Radio.Wording.Delivered, FontSize = 11, FontWeight = FontWeights.Medium, Foreground = colour });
            }
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(state, latest.Sending ? "Sending" : latest.ReadAt != null ? "Read" : "Delivered, not read yet");
            column.Children.Add(state);
        }
        return column;
    }
}

/// Buttons side by side, on as many lines as they need.
sealed class WrapRow : Panel
{
    public double Spacing { get; set; }

    protected override Windows.Foundation.Size MeasureOverride(Windows.Foundation.Size available)
    {
        double x = 0, y = 0, line = 0, widest = 0;
        foreach (var child in Children)
        {
            child.Measure(new Windows.Foundation.Size(available.Width, double.PositiveInfinity));
            var size = child.DesiredSize;
            if (x > 0 && x + size.Width > available.Width) { y += line + Spacing; x = 0; line = 0; }
            x += size.Width + Spacing;
            line = Math.Max(line, size.Height);
            widest = Math.Max(widest, x - Spacing);
        }
        return new Windows.Foundation.Size(double.IsInfinity(available.Width) ? widest : Math.Min(widest, available.Width), y + line);
    }

    protected override Windows.Foundation.Size ArrangeOverride(Windows.Foundation.Size final)
    {
        double x = 0, y = 0, line = 0;
        foreach (var child in Children)
        {
            var size = child.DesiredSize;
            if (x > 0 && x + size.Width > final.Width) { y += line + Spacing; x = 0; line = 0; }
            child.Arrange(new Windows.Foundation.Rect(x, y, size.Width, size.Height));
            x += size.Width + Spacing;
            line = Math.Max(line, size.Height);
        }
        return final;
    }
}
