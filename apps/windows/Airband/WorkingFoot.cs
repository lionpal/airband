// Who is at work, at the foot of the chat, where a chat shows who is typing (the Mac's WorkingFoot.swift): their
// badges, overlapping, the core's words for them, and three dots going. What one of them is doing now comes up over
// its badge, typed out a letter at a time, one agent after another (the Mac's Ticker). A click slides up the live
// panel. Its room is kept when nobody is at work, so the chat above never moves as agents start and stop.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using Microsoft.UI.Xaml.Shapes;
using uniffi.airband_radio;

namespace Airband;

sealed class WorkingFoot : Grid
{
    /// How many badges are drawn; past that, the count says the rest. How far along each sits from the one before.
    const int Most = 5;
    const double Step = 16;
    /// The bubble's one line, kept free over the badges, and all of it.
    const double BubbleRoom = 26;
    public const double Tall = 2 + BubbleRoom + 6 + 24;

    readonly StackPanel line = new() { Orientation = Orientation.Horizontal, Spacing = 10, Height = 24 };
    readonly Grid pile = new();
    readonly TextBlock words = new() { FontSize = 14, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Quiet), VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis };
    /// The bubble and its tail, shown and moved together.
    readonly Grid bubble = new() { HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Bottom, Opacity = 0, IsHitTestVisible = false };
    readonly TextBlock doing = new() { MaxLines = 1, FontSize = 12, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Soft), TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = 280 };
    /// Whether he has animations on: with them off, the steps are not typed out.
    static readonly Windows.UI.ViewManagement.UISettings Settings = new();
    DeskWorker[] workers = [];
    string shape = "";

    // the ticker: whose step is showing, how much of it, and what was last shown for each, so a step an agent is
    // still on is typed out once and not again and again
    readonly Microsoft.UI.Dispatching.DispatcherQueueTimer timer;
    readonly Dictionary<string, string> told = [];
    int turn;
    string? who;
    string typing = "";
    int letters;
    int holding;

    readonly Button press;

    public WorkingFoot(Action open)
    {
        Height = Tall;
        Padding = new Thickness(6, 2, 0, 0);
        Background = Palette.Clear;
        RowDefinitions.Add(new RowDefinition { Height = new GridLength(BubbleRoom) });
        RowDefinitions.Add(new RowDefinition { Height = new GridLength(6) });
        RowDefinitions.Add(new RowDefinition { Height = new GridLength(24) });

        var caret = new Rectangle { Width = 1.5, Height = 12, Fill = Palette.Brush(Palette.Signal), Margin = new Thickness(2, 0, 0, 0) };
        Blink(caret);
        var inside = new StackPanel { Orientation = Orientation.Horizontal };
        inside.Children.Add(doing);
        inside.Children.Add(caret);
        var face = Windows.UI.Color.FromArgb(255, 30, 33, 34);
        bubble.Children.Add(new Border
        {
            Child = inside,
            Padding = new Thickness(9, 5, 9, 5),
            CornerRadius = new CornerRadius(9),
            Background = new SolidColorBrush(face),
            BorderBrush = new SolidColorBrush(Windows.UI.Color.FromArgb(255, 46, 49, 51)),
            BorderThickness = new Thickness(1),
        });
        // its tail, down to the badge of the agent it comes out of (TeamTicker.swift's DoingBubble)
        bubble.Children.Add(new Rectangle
        {
            Width = 7, Height = 7, Fill = new SolidColorBrush(face),
            HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(8, 0, 0, -3.5),
            RenderTransform = new RotateTransform { Angle = 45, CenterX = 3.5, CenterY = 3.5 },
        });
        Children.Add(bubble);

        line.Children.Add(pile);
        line.Children.Add(words);
        line.Children.Add(Dots());
        // a button, so the live panel opens from the keyboard and to a screen reader as well
        press = new Button { Content = line, Padding = new Thickness(0), Background = Palette.Clear, BorderThickness = new Thickness(0), HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Stretch };
        press.Click += (_, _) => { if (workers.Length > 0) open(); };
        SetRow(press, 2);
        Children.Add(press);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAccessibilityView(bubble, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);

        timer = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread().CreateTimer();
        timer.Interval = TimeSpan.FromMilliseconds(18);
        timer.Tick += (_, _) => Tick();
        // it ticks only while there is a step to type or one to hold on screen: an idle foot wakes nothing
        Loaded += (_, _) => { shownNow = true; Wake(); };
        Unloaded += (_, _) => { shownNow = false; timer.Stop(); };
    }

    /// It is on screen.
    bool shownNow;

    /// Tick again, when on screen and some agent has a step it has not shown yet.
    void Wake()
    {
        if (shownNow && !timer.IsRunning && workers.Any(w => w.Doing is { } d && (!told.TryGetValue(w.Id, out var was) || was != d))) timer.Start();
    }

    public void Draw(DeskWorker[] now)
    {
        workers = now;
        Wake();
        var shown = string.Join("\u0001", now.Select(w => w.Id + w.Badge + w.Colour + w.Subagents + w.Callsign));
        press.Visibility = now.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        if (shown == shape) return;
        shape = shown;
        pile.Children.Clear();
        pile.Children.Add(Pile(now, Most, Step, 22, Palette.Ground));
        words.Text = now.Length == 0 ? "" : AirbandRadioMethods.WorkingWords(now.Select(w => w.Callsign).ToArray(), (uint)now.Sum(w => w.Subagents));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(press, words.Text);
    }

    /// Agents' badges, overlapping, each ringed in the colour behind it so the next reads apart: the first `most`,
    /// then how many more as a tile of its own. The working line draws it, and so can the Poke button.
    public static FrameworkElement Pile(IReadOnlyList<DeskWorker> agents, int most, double step, double size, Windows.UI.Color ground)
    {
        var canvas = new Canvas { Height = size };
        var corner = size * 7 / 22;
        var x = 0.0;
        foreach (var a in agents.Take(most))
        {
            var badge = Marks.Badge(a.Badge, a.Colour, size);
            var ring = new Border { Child = badge, Background = Palette.Brush(ground), BorderBrush = Palette.Brush(ground), BorderThickness = new Thickness(2), CornerRadius = new CornerRadius(corner + 1), Margin = new Thickness(-1) };
            Canvas.SetLeft(ring, x - 1);
            Canvas.SetTop(ring, -1);
            canvas.Children.Add(ring);
            x += step;
        }
        if (agents.Count > most)
        {
            var more = new Border
            {
                MinWidth = size, Height = size, Padding = new Thickness(size / 4.4, 0, size / 4.4, 0), CornerRadius = new CornerRadius(corner),
                Background = Palette.Brush(Palette.Raised), BorderBrush = Palette.Brush(ground), BorderThickness = new Thickness(2),
                Child = new TextBlock { Text = $"+{agents.Count - most}", FontSize = size / 2, FontWeight = FontWeights.Bold, Foreground = Palette.Brush(Palette.Soft), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center },
            };
            Canvas.SetLeft(more, x);
            canvas.Children.Add(more);
            x += step;
        }
        canvas.Width = agents.Count == 0 ? 0 : x - step + size;
        return canvas;
    }

    /// Three dots that rise and fade in turn, each a third of a beat after the one before.
    static FrameworkElement Dots()
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, VerticalAlignment = VerticalAlignment.Center, Height = 10 };
        for (var i = 0; i < 3; i++)
        {
            var dot = new Ellipse { Width = 5, Height = 5, Fill = Palette.Brush(Palette.Signal), RenderTransform = new TranslateTransform(), VerticalAlignment = VerticalAlignment.Center };
            var story = new Storyboard { RepeatBehavior = RepeatBehavior.Forever, BeginTime = TimeSpan.FromSeconds(0.4 * i) };
            var rise = new DoubleAnimation { From = 0, To = -2, Duration = TimeSpan.FromSeconds(0.6), AutoReverse = true, EasingFunction = new SineEase() };
            Storyboard.SetTarget(rise, dot.RenderTransform);
            Storyboard.SetTargetProperty(rise, "Y");
            var fade = new DoubleAnimation { From = 0.35, To = 1, Duration = TimeSpan.FromSeconds(0.6), AutoReverse = true, EasingFunction = new SineEase() };
            Storyboard.SetTarget(fade, dot);
            Storyboard.SetTargetProperty(fade, "Opacity");
            story.Children.Add(rise);
            story.Children.Add(fade);
            dot.Loaded += (_, _) => story.Begin();
            dot.Unloaded += (_, _) => story.Stop();
            row.Children.Add(dot);
        }
        return row;
    }

    static void Blink(UIElement caret)
    {
        var story = new Storyboard { RepeatBehavior = RepeatBehavior.Forever };
        var blink = new DoubleAnimationUsingKeyFrames();
        blink.KeyFrames.Add(new DiscreteDoubleKeyFrame { KeyTime = TimeSpan.Zero, Value = 1 });
        blink.KeyFrames.Add(new DiscreteDoubleKeyFrame { KeyTime = TimeSpan.FromSeconds(0.35), Value = 0 });
        blink.KeyFrames.Add(new DiscreteDoubleKeyFrame { KeyTime = TimeSpan.FromSeconds(0.7), Value = 1 });
        Storyboard.SetTarget(blink, caret);
        Storyboard.SetTargetProperty(blink, "Opacity");
        story.Children.Add(blink);
        if (caret is FrameworkElement e) { e.Loaded += (_, _) => story.Begin(); e.Unloaded += (_, _) => story.Stop(); }
    }

    /// One beat of the ticker (18 ms): a letter more, or the hold after the last, or the next agent's step.
    void Tick()
    {
        if (holding > 0)
        {
            holding--;
            // the step goes after it has been read (1.7 s), and the next comes after a pause (0.9 s)
            if (holding == 50) bubble.Opacity = 0;
            if (holding == 0) who = null;
            return;
        }
        if (who != null)
        {
            if (letters < typing.Length) { doing.Text = typing[..++letters]; return; }
            holding = 94 + 50;
            return;
        }
        // only what is new: a step an agent is still on is shown once
        var busy = workers.Where(w => w.Doing is { } d && (!told.TryGetValue(w.Id, out var was) || was != d)).ToList();
        // nothing new: it sleeps until an agent has a new step (Draw wakes it)
        if (busy.Count == 0) { timer.Stop(); return; }
        if (!Settings.AnimationsEnabled) { holding = 40; return; }
        var pick = busy[turn++ % busy.Count];
        var at = Array.FindIndex(workers, w => w.Id == pick.Id);
        if (at >= Most) { told[pick.Id] = pick.Doing!; return; }
        told[pick.Id] = pick.Doing!;
        who = pick.Id;
        typing = pick.Doing!;
        letters = 0;
        doing.Text = "";
        bubble.Margin = new Thickness(at * Step, 0, 0, 0);
        bubble.Opacity = 1;
    }
}
