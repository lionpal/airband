// Everything in the chat around its lines, as the Mac's FeedView.swift, FeedView+Top.swift and Messages.swift draw
// it: what shows before there is anything to show (connecting, no agents yet, no computer answering and what to
// try), the way back to everyone's chat with what the other teams said meanwhile, the line he opened from a
// notification (scrolled to and marked, or why it is not there), what he sent that has not gone yet, who is at
// work at the foot and the live panel it opens, and everyone's chat drawn behind a team's as he swipes back to it.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class FeedPanel
{
    /// He asked to start a new agent from the chat of everyone that has none: set by what starts one.
    public static Action<XamlRoot>? NewAgentWanted;

    WorkingFoot foot = null!;
    LivePanel live = null!;
    readonly StackPanel blank = new() { Spacing = 10, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, MaxWidth = 420, Padding = new Thickness(32, 0, 32, 0) };
    string blankShape = "";
    readonly Border connecting = new() { HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(0, 0, 0, 8), Padding = new Thickness(12, 5, 12, 5), CornerRadius = new CornerRadius(14), Background = Palette.Brush(Palette.Raised, 0.92), Visibility = Visibility.Collapsed };
    readonly Button back = new() { Width = 40, Height = 40, Padding = new Thickness(0), CornerRadius = new CornerRadius(20), HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(10, 6, 0, 0), Background = Palette.Brush(Palette.Field), BorderThickness = new Thickness(0), Visibility = Visibility.Collapsed };
    readonly InfoBadge elsewhere = new() { HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, -4, -5, 0), IsHitTestVisible = false };
    readonly Grid behind = new() { Background = Palette.Brush(Palette.Ground), Visibility = Visibility.Collapsed, IsHitTestVisible = false };
    readonly Border edge = new() { Width = 24, HorizontalAlignment = HorizontalAlignment.Left, Background = Palette.Clear, ManipulationMode = ManipulationModes.TranslateX };
    /// The opening he was last taken to: each is scrolled to once.
    string? scrolledTo;

    /// The parts of the chat beyond its lines and the box he types in: called once, at the end of the constructor.
    void Around()
    {
        // who is at work, where the plain line of names was
        working.Visibility = Visibility.Collapsed;
        foot = new WorkingFoot(() => live.Show(true)) { Margin = new Thickness(20, 0, 16, 0) };
        SetRow(foot, 1);
        Children.Add(foot);

        empty.Visibility = Visibility.Collapsed;
        Children.Add(blank);
        connecting.Child = Row(new ProgressRing { IsActive = true, Width = 14, Height = 14, Foreground = Palette.Brush(Palette.Quiet) }, new TextBlock { Text = Radio.Wording.Connecting, FontSize = 13, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Soft) });
        Children.Add(connecting);

        // back to everyone's chat: what the other teams said since he last looked is on it
        var arrow = new Grid();
        arrow.Children.Add(new FontIcon { Glyph = "", FontSize = 14 });
        back.Content = arrow;
        back.Click += (_, _) => radio.Look();
        Children.Add(back);
        Children.Add(elsewhere);

        // the swipe back from the left edge, under the finger, with everyone's chat coming into view behind
        Children.Insert(0, behind);
        list.RenderTransform = new TranslateTransform();
        edge.ManipulationStarted += (_, _) => { if (radio.View is { } v && Inside(v)) Behind(v); };
        edge.ManipulationDelta += (_, e) => { if (behind.Visibility == Visibility.Visible) Pull(Math.Max(0, e.Cumulative.Translation.X)); };
        edge.ManipulationCompleted += (_, e) =>
        {
            if (behind.Visibility != Visibility.Visible) return;
            var far = e.Cumulative.Translation.X > ActualWidth * 0.4 || e.Velocities.Linear.X > 1.0;
            Pull(0);
            behind.Visibility = Visibility.Collapsed;
            if (far) radio.Look();
        };
        Children.Add(edge);

        live = new LivePanel(radio);
        SetRowSpan(live, 3);
        Children.Add(live);

        Answers.TypeWanted = () => box.Focus(FocusState.Programmatic);
        LineState.Changed += () => { if (radio.View is { } v) Draw(v); };
    }

    static StackPanel Row(params UIElement[] children)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 7 };
        foreach (var c in children) row.Children.Add(c);
        return row;
    }

    /// Looking at one team or one agent, not everyone.
    static bool Inside(DeskView view) => view.Focus.Room != null || view.Focus.Agent != null;

    /// Paired, every computer heard from, and no agent anywhere, on the chat of everyone: the way to start one.
    /// Not while what he sent is still to be dealt with, or a notification he opened is being found.
    static bool NoAgents(DeskView view) => view.NoAgents && !Inside(view) && view.Sending.Length == 0 && view.Takes.Length == 0 && view.Opening == null;

    /// The chat's lines, oldest first, then the one he opened from a notification while it is not here, then what
    /// he sent that has not gone yet: each drawn again only when what it shows changed.
    List<FrameworkElement> Lines(DeskView view)
    {
        var picked = view.Composer.Picked;
        var latest = view.Latest;
        var following = AirbandRadioMethods.FeedFollowing(view.Feed).ToHashSet();
        var fresh = new List<FrameworkElement>(view.Feed.Length + view.Sending.Length + 1);
        var keep = new HashSet<string>();
        FrameworkElement Kept(string key, string shape, Func<FrameworkElement> build)
        {
            keep.Add(key);
            if (!drawn.TryGetValue(key, out var was) || was.shape != shape)
            {
                was = (shape, build());
                drawn[key] = was;
            }
            return was.line;
        }
        foreach (var m in view.Feed)
        {
            var mine = latest?.Message == m.Id ? latest : null;
            var follows = following.Contains(m.Id);
            fresh.Add(Kept(m.Id, MessageCard.Shape(m, view, picked == m.Id, mine, follows), () => MessageCard.Build(radio, m, view, picked == m.Id, mine, follows)));
        }
        if (view.Opening is { } opening && opening.State is not OpeningState.Here)
            fresh.Add(Kept("opening", opening.Message + opening.State, () => OpeningLine(opening)));
        foreach (var o in view.Sending)
            fresh.Add(Kept("unsent:" + o.Id, string.Join("\u0001", o.Shown, o.Stage, o.NotDelivered, o.TakeOver, o.Pick, o.Trying, o.TryingSince, string.Join("\u0002", o.Pictures.Select(p => p.Id)), string.Join("\u0002", o.Files.Select(f => f.Name + f.Sent))), () => Unsent(o)));
        foreach (var gone in drawn.Keys.Where(k => !keep.Contains(k)).ToList()) drawn.Remove(gone);
        return fresh;
    }

    /// Everything but the lines, after they are drawn.
    void DrawAround(DeskView view)
    {
        var none = view.Feed.Length == 0 && view.Sending.Length == 0 && view.Takes.Length == 0 || NoAgents(view);
        list.Visibility = none ? Visibility.Collapsed : Visibility.Visible;
        blank.Visibility = none ? Visibility.Visible : Visibility.Collapsed;
        if (none) Blank(view);
        // the chat he has stays readable with the computer out of reach; this says why it is still
        connecting.Visibility = !none && view.Connecting ? Visibility.Visible : Visibility.Collapsed;

        var inside = Inside(view);
        back.Visibility = inside ? Visibility.Visible : Visibility.Collapsed;
        elsewhere.Value = (int)view.UnreadElsewhere;
        elsewhere.Visibility = inside && view.UnreadElsewhere > 0 ? Visibility.Visible : Visibility.Collapsed;
        elsewhere.Margin = new Thickness(10 + 40 - 14, 2, 0, 0);
        elsewhere.HorizontalAlignment = HorizontalAlignment.Left;
        var name = view.UnreadElsewhere > 0 ? $"{Radio.Feed.AllTeams}, {view.UnreadElsewhere} unread" : Radio.Feed.AllTeams;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(back, name);
        ToolTipService.SetToolTip(back, name + " (Ctrl+0)");
        edge.Visibility = inside ? Visibility.Visible : Visibility.Collapsed;
        // room over the first line for the way back
        list.Padding = new Thickness(12, inside ? 50 : 0, 12, 8);

        foot.Draw(view.Working);
        live.Draw(view);

        // opened from a notification: once the chat has it, that line is brought into view
        if (view.Opening is { State: OpeningState.Here } opening && opening.Message != scrolledTo && drawn.TryGetValue(opening.Message, out var line))
        {
            scrolledTo = opening.Message;
            DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () => list.ScrollIntoView(line.line, ScrollIntoViewAlignment.Default));
        }
        if (view.Opening is null) scrolledTo = null;

        Conversation.Follow(radio, view, XamlRoot);
        Pictures.Follow(view);
    }

    /// Nothing to show, said in the middle of where it would be.
    void Blank(DeskView view)
    {
        var words = Radio.Feed;
        var no = NoAgents(view);
        var shape = string.Join("\u0001", view.Connecting, view.Online, no, view.Rooms.Length == 0, view.NoAgents, view.CannotReach);
        if (shape == blankShape) return;
        blankShape = shape;
        blank.Children.Clear();
        TextBlock Said(string text, double size, Windows.UI.Color colour, bool strong = true) => new() { Text = text, FontSize = size, FontWeight = strong ? FontWeights.SemiBold : FontWeights.Normal, Foreground = Palette.Brush(colour), TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center };
        if (view.Connecting)
        {
            blank.Children.Add(new ProgressRing { IsActive = true, Width = 32, Height = 32, Foreground = Palette.Brush(Palette.Quiet), Margin = new Thickness(0, 0, 0, 4) });
            blank.Children.Add(Said(Radio.Wording.Connecting, 17, Palette.Quiet));
        }
        else if (view.Online)
        {
            if (no)
            {
                // one line and the button that starts an agent
                blank.Spacing = 18;
                var mark = new Image { Width = 64, Height = 64, Source = new Microsoft.UI.Xaml.Media.Imaging.BitmapImage(new Uri(Path.Combine(AppContext.BaseDirectory, "Assets", "airband-256.png"))) };
                blank.Children.Add(new Border { Child = mark, CornerRadius = new CornerRadius(15), HorizontalAlignment = HorizontalAlignment.Center });
                blank.Children.Add(Said(words.NoAgents, 19, Palette.Ink));
                var start = new Button { HorizontalAlignment = HorizontalAlignment.Center, MinHeight = 52, Padding = new Thickness(24, 0, 24, 0), CornerRadius = new CornerRadius(16), Background = Palette.Brush(Palette.Ink), Foreground = Palette.Brush(Palette.Ground), BorderThickness = new Thickness(0) };
                start.Content = Row(new FontIcon { Glyph = "", FontSize = 15 }, new TextBlock { Text = words.NewAgent, FontSize = 17, FontWeight = FontWeights.SemiBold });
                Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(start, words.NewAgent);
                start.Click += (_, _) => NewAgentWanted?.Invoke(XamlRoot);
                start.Visibility = NewAgentWanted is null ? Visibility.Collapsed : Visibility.Visible;
                blank.Children.Add(start);
            }
            else if (view.Rooms.Length == 0 && !view.NoAgents)
            {
                // a computer has answered and another not yet: its agents may be on their way, so nothing is said
                blank.Children.Add(new ProgressRing { IsActive = true, Width = 32, Height = 32, Foreground = Palette.Brush(Palette.Quiet) });
            }
            else blank.Children.Add(Said(Radio.Wording.NoMessages, 17, Palette.Quiet));
        }
        else
        {
            blank.Spacing = 10;
            blank.Children.Add(new FontIcon { Glyph = "", FontSize = 26, Foreground = Palette.Brush(Palette.Dim), Margin = new Thickness(0, 0, 0, 4) });
            blank.Children.Add(Said(view.CannotReach, 19, Palette.Ink));
            var check = new TextBlock { FontSize = 16, Foreground = Palette.Brush(Palette.Quiet), TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Center, LineHeight = 23, HorizontalAlignment = HorizontalAlignment.Center };
            check.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = words.CheckOnlineBefore });
            check.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = words.StatusCommand, FontFamily = new FontFamily("Cascadia Mono, Consolas"), FontSize = 15, Foreground = Palette.Brush(Palette.Ink) });
            check.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = words.CheckOnlineAfter });
            blank.Children.Add(check);
            var again = new Button { HorizontalAlignment = HorizontalAlignment.Center, MinHeight = 46, Padding = new Thickness(20, 0, 20, 0), Margin = new Thickness(0, 12, 0, 0), CornerRadius = new CornerRadius(15), Background = Palette.Brush(Palette.Ink), Foreground = Palette.Brush(Palette.Ground), BorderThickness = new Thickness(0) };
            again.Content = Row(new FontIcon { Glyph = "", FontSize = 15 }, new TextBlock { Text = words.TryAgain, FontSize = 16, FontWeight = FontWeights.SemiBold });
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(again, words.TryAgain);
            again.Click += (_, _) => radio.Reconnect();
            blank.Children.Add(again);
        }
    }

    /// Opened from a notification while the message is not in front of him: the chat is catching up to it, or it is
    /// not there and why. A click lets it go.
    FrameworkElement OpeningLine(DeskOpening opening)
    {
        if (opening.State is OpeningState.Gone gone)
        {
            var b = new HyperlinkButton { Content = new TextBlock { Text = gone.Said, FontSize = 13, Foreground = Palette.Brush(Palette.Quiet), TextWrapping = TextWrapping.Wrap }, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 6, 0, 6) };
            b.Click += (_, _) => radio.CloseOpening();
            return b;
        }
        var row = Row(new ProgressRing { IsActive = true, Width = 16, Height = 16 }, new TextBlock { Text = Radio.Feed.CatchingUp, FontSize = 13, Foreground = Palette.Brush(Palette.Quiet) });
        row.HorizontalAlignment = HorizontalAlignment.Center;
        row.Margin = new Thickness(0, 6, 0, 6);
        return row;
    }

    /// Something he sent that is on its way or was not delivered. Once it has been tried for a while it says how the
    /// last try went. One not delivered says why, in the core's line, and stays: to try again, copy or delete, and
    /// to take over the agent it did not reach when the core says that can be done.
    FrameworkElement Unsent(DeskOutgoing o)
    {
        var words = Radio.Feed;
        var column = new StackPanel { Spacing = 5, HorizontalAlignment = HorizontalAlignment.Right, MaxWidth = 600, Margin = new Thickness(50, 4, 4, 4) };
        if (o.Pictures.Length > 0)
        {
            var pictures = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, HorizontalAlignment = HorizontalAlignment.Right, Opacity = o.NotDelivered == null ? 1 : 0.6 };
            foreach (var p in o.Pictures)
            {
                var frame = new Border { Width = 64, Height = 64, CornerRadius = new CornerRadius(12), Background = Palette.Brush(Palette.Raised) };
                if (p.OnPhone is { } path && File.Exists(path)) frame.Child = new Image { Stretch = Stretch.UniformToFill, Source = new Microsoft.UI.Xaml.Media.Imaging.BitmapImage(new Uri(path)) { DecodePixelWidth = 192 } };
                pictures.Children.Add(frame);
            }
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(pictures, o.Pictures.Length == 1 ? words.Picture : $"{o.Pictures.Length} pictures");
            column.Children.Add(pictures);
        }
        if (o.Files.Length > 0) column.Children.Add(Pictures.SentFiles(o.Files));
        var text = new TextBlock { Text = o.Shown, FontSize = 16, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Ground), TextWrapping = TextWrapping.Wrap, MaxLines = 5, TextTrimming = TextTrimming.CharacterEllipsis };
        var bubble = new Border { Child = text, Padding = new Thickness(14, 9, 14, 9), CornerRadius = new CornerRadius(18), HorizontalAlignment = HorizontalAlignment.Right, Background = Palette.Brush(Palette.Ink, o.NotDelivered == null ? 0.45 : 0.3) };
        // cut to five lines like a sent one: a click opens it, another closes it
        bubble.Tapped += (_, _) => text.MaxLines = text.MaxLines == 0 ? 5 : 0;
        column.Children.Add(bubble);
        TextBlock Line(string s, Windows.UI.Color c) => new() { Text = s, FontSize = 13, Foreground = Palette.Brush(c), TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Right, HorizontalAlignment = HorizontalAlignment.Right };
        if (o.NotDelivered is { } why)
        {
            column.Children.Add(Line(why, Palette.Ask));
            var acts = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 18, HorizontalAlignment = HorizontalAlignment.Right };
            HyperlinkButton Act(string name, Windows.UI.Color c, Action act)
            {
                var b = new HyperlinkButton { Content = new TextBlock { Text = name, FontSize = 14, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(c) }, Padding = new Thickness(0) };
                b.Click += (_, _) => act();
                acts.Children.Add(b);
                return b;
            }
            Act(words.Delete, Palette.Quiet, () => radio.DiscardUnsent(o));
            Act(words.Copy, Palette.Quiet, () => MessageCard.Copy(o.Text));
            if (o.Pick) Act(words.PickAgent, Palette.Ink, () => radio.PickFor(o));
            else Act(words.TryAgain, Palette.Ink, () => radio.SendAgain(o));
            column.Children.Add(acts);
            if (o.TakeOver is { } id && radio.Member(id) is { } found)
            {
                var take = new HyperlinkButton { Content = new TextBlock { Text = words.TakeOverAndSend, FontSize = 14, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Ink) }, Padding = new Thickness(0), HorizontalAlignment = HorizontalAlignment.Right };
                take.Click += async (_, _) =>
                {
                    if (await Overlay.Ask(take.XamlRoot, AirbandRadioMethods.TakeOverTitle(found.agent.Callsign), words.TakeOverSendLine, words.TakeOverAndSend)) radio.TakeOverAndSend(o);
                };
                column.Children.Add(take);
            }
        }
        else if (o.Stage == Stage.Left) column.Children.Add(Line(words.WaitingForComputer, Palette.Quiet));
        else if (o.Trying is { } trying)
        {
            var since = o.TryingSince is { } at ? $"{words.TryingSince} {DateTimeOffset.FromUnixTimeMilliseconds((long)at).ToLocalTime():t}." : words.Trying;
            column.Children.Add(Line($"{since} {trying}", Palette.Quiet));
        }
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(column, (o.NotDelivered == null ? "Sending: " : "Not delivered: ") + o.Shown);
        return column;
    }

    /// The end of everyone's chat, drawn still behind this one as he swipes it away to the right.
    void Behind(DeskView view)
    {
        behind.Children.Clear();
        var lines = new StackPanel { Spacing = 14, VerticalAlignment = VerticalAlignment.Bottom, Padding = new Thickness(20, 0, 20, 10) };
        foreach (var m in view.Behind) lines.Children.Add(MessageCard.Build(radio, m, view, false, null, false));
        behind.Children.Add(lines);
        behind.Children.Add(new Border { Background = Palette.Brush(Microsoft.UI.Colors.Black, 0.35), Tag = "shade" });
        behind.RenderTransform = new TranslateTransform();
        behind.Visibility = Visibility.Visible;
        list.Background = Palette.Brush(Palette.Ground);
    }

    /// The chat pulled `by` to the right; everyone's comes into place behind it as it is uncovered.
    void Pull(double by)
    {
        var width = Math.Max(1, ActualWidth);
        var shown = Math.Min(1, by / width);
        ((TranslateTransform)list.RenderTransform).X = by;
        if (behind.RenderTransform is TranslateTransform t) t.X = -width * 0.3 * (1 - shown);
        if (behind.Children.OfType<Border>().FirstOrDefault(b => (string?)b.Tag == "shade") is { } shade) shade.Opacity = 1 - shown;
        if (by == 0) list.Background = null;
    }
}
