// The grid, as on the Mac: every agent at work or waiting on him, each a small live window on its own chat, grouped
// by team, the way a wall of cameras shows every room at once. Who is on it is the core's to say (`grid`); each box's
// lines are the core's too (`Desk.recent`). A click, Enter, or a screen reader's Open opens that agent's chat.
// Columns follow the window's width.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class AgentGridPanel : Grid
{
    /// How many of an agent's newest lines a box draws: more than fit, so it is always full to its top.
    const uint Lines = 8;
    const double BoxHeight = 280;

    readonly Radio radio;
    readonly Action<string> open;
    readonly StackPanel teams = new() { Spacing = 22, Padding = new Thickness(20, 4, 20, 20) };
    readonly TextBlock nobody = new() { Text = Radio.Wording.NobodyAtWork, FontSize = 15, FontWeight = FontWeights.Medium, Opacity = 0.6, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
    readonly Dictionary<string, (string shape, FrameworkElement box)> boxes = [];

    public AgentGridPanel(Radio radio, Action<string> open)
    {
        this.radio = radio;
        this.open = open;
        Children.Add(new ScrollViewer { Content = teams });
        Children.Add(nobody);
    }

    public void Draw(DeskView view)
    {
        var shown = AirbandRadioMethods.Grid(view.Rooms);
        nobody.Visibility = shown.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        // every box lets go of the panel it was in, so it can go into this drawing's
        foreach (var old in teams.Children.OfType<StackPanel>()) (old.Children.LastOrDefault() as Panel)?.Children.Clear();
        teams.Children.Clear();
        var keep = new HashSet<string>();
        foreach (var team in shown)
        {
            var section = new StackPanel { Spacing = 10 };
            var head = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            head.Children.Add(new Border { Width = 4, Height = 16, CornerRadius = new CornerRadius(2), Background = Palette.Brush(Palette.Team(team.Room.Colour)) });
            head.Children.Add(new TextBlock { Text = team.Room.Name, FontSize = 15, FontWeight = FontWeights.SemiBold });
            section.Children.Add(head);
            var columns = new Columns { MinWidth = 300, Spacing = 12 };
            foreach (var agent in team.Agents)
            {
                var lines = radio.Desk.Recent(agent.Id, Lines);
                var shape = Shape(agent, team.Room.Colour, lines);
                keep.Add(agent.Id);
                if (!boxes.TryGetValue(agent.Id, out var was) || was.shape != shape)
                {
                    was = (shape, Box(agent, team.Room.Colour, lines));
                    boxes[agent.Id] = was;
                }
                columns.Children.Add(was.box);
            }
            section.Children.Add(columns);
            teams.Children.Add(section);
        }
        foreach (var gone in boxes.Keys.Where(k => !keep.Contains(k)).ToList()) boxes.Remove(gone);
    }

    static string Shape(DeskMember a, byte? colour, ChatMessage[] lines) =>
        string.Join("\u0001", a.Callsign, a.Badge, a.State, a.Doing, colour, string.Join("\u0002", lines.Select(m => $"{m.Id}|{m.Text}|{m.Open}|{m.His}|{m.NeedsYou}")));

    /// One agent: who it is, then the newest of its chat with the newest at the bottom, and its question with the
    /// answers to click while it is asking. The border breathes while it works and is amber while it waits on him.
    FrameworkElement Box(DeskMember agent, byte? colour, ChatMessage[] lines)
    {
        var working = agent.State == AgentState.Working;
        var asking = agent.State == AgentState.Asking;
        var layout = new Grid { Height = BoxHeight };
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        layout.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

        var head = new Grid { Padding = new Thickness(12, 10, 12, 10), ColumnSpacing = 8 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.Children.Add(Marks.Badge(agent.Badge, colour, 22));
        var name = new TextBlock { Text = agent.Callsign, FontSize = 14, FontWeight = FontWeights.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center };
        SetColumn(name, 1);
        head.Children.Add(name);
        var dot = Marks.Dot(agent.State);
        SetColumn(dot, 2);
        head.Children.Add(dot);
        layout.Children.Add(head);

        // the newest at the bottom; what does not fit goes off the top, faded
        var said = new StackPanel { Spacing = 8, VerticalAlignment = VerticalAlignment.Bottom, Padding = new Thickness(12, 0, 12, 12) };
        foreach (var m in lines) said.Children.Add(Line(m));
        if (working && agent.Doing is { Length: > 0 } doing) said.Children.Add(new TextBlock { Text = doing, MaxLines = 1, FontSize = 12, Foreground = Palette.Brush(Palette.Quiet), TextTrimming = TextTrimming.CharacterEllipsis });
        var window = new Grid();
        window.Children.Add(said);
        window.Children.Add(new Border
        {
            Height = 28,
            VerticalAlignment = VerticalAlignment.Top,
            IsHitTestVisible = false,
            Background = new LinearGradientBrush
            {
                StartPoint = new Windows.Foundation.Point(0, 0),
                EndPoint = new Windows.Foundation.Point(0, 1),
                GradientStops = { new GradientStop { Color = Palette.Card, Offset = 0 }, new GradientStop { Color = Windows.UI.Color.FromArgb(0, Palette.Card.R, Palette.Card.G, Palette.Card.B), Offset = 1 } },
            },
        });
        window.SizeChanged += (_, e) => window.Clip = new RectangleGeometry { Rect = new Windows.Foundation.Rect(0, 0, e.NewSize.Width, e.NewSize.Height) };
        SetRow(window, 1);
        layout.Children.Add(window);

        var edge = new SolidColorBrush(asking ? WithAlpha(Palette.Ask, 0.6) : working ? WithAlpha(Palette.Signal, 0.15) : Palette.Raised);
        var box = new Border { Child = layout, CornerRadius = new CornerRadius(16), Background = Palette.Brush(Palette.Card), BorderBrush = edge, BorderThickness = new Thickness(1.5) };
        if (working) Breathe(box, edge);
        box.Tapped += (_, e) =>
        {
            if (e.OriginalSource is DependencyObject source && Inside<ButtonBase>(source, box)) return;
            open(agent.Id);
        };
        box.PointerEntered += (_, _) => box.Background = Palette.Brush(Palette.Field);
        box.PointerExited += (_, _) => box.Background = Palette.Brush(Palette.Card);
        ToolTipService.SetToolTip(box, "Open chat");
        // reached and opened from the keyboard and a screen reader too (OpenableBox.cs)
        var holder = new OpenableBox(() => open(agent.Id)) { Content = box };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(holder, $"{agent.Callsign}, {AirbandRadioMethods.SpokenState(agent.State)}");
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetHelpText(holder, "Open chat");
        return holder;
    }

    /// One line of an agent's chat, small: what it said on the left, what he said on the right, and a question
    /// still waiting on him with its answers.
    FrameworkElement Line(ChatMessage m)
    {
        if (m.His)
        {
            var bubble = new Border { Background = Palette.Brush(Palette.Raised), CornerRadius = new CornerRadius(12), Padding = new Thickness(10, 6, 10, 6), HorizontalAlignment = HorizontalAlignment.Right };
            bubble.Child = new TextBlock { Text = m.Text, FontSize = 12.5, TextWrapping = TextWrapping.Wrap, MaxLines = 3, TextTrimming = TextTrimming.CharacterEllipsis };
            return bubble;
        }
        if (m.Open)
        {
            var question = new StackPanel { Spacing = 8 };
            var words = ProseView.Line(m.Text, 13, Palette.Ink, maxLines: 5, select: false);
            words.FontWeight = FontWeights.SemiBold;
            question.Children.Add(words);
            // a question that takes several answers is answered in its chat, where they can be marked
            if (!m.Multiple) question.Children.Add(Answers.Row(radio, m, small: true));
            return new Border { Child = question, Padding = new Thickness(10), CornerRadius = new CornerRadius(12), Background = Palette.Brush(Palette.Field), BorderBrush = Palette.Brush(Palette.Ask, 0.45), BorderThickness = new Thickness(1) };
        }
        return ProseView.Line(m.Text, 12.5, m.NeedsYou ? Palette.Ink : Palette.Soft, maxLines: 4, select: false);
    }

    /// The border's slow pulse while it works.
    static void Breathe(Border box, SolidColorBrush edge)
    {
        var pulse = new ColorAnimation
        {
            From = WithAlpha(Palette.Signal, 0.15),
            To = WithAlpha(Palette.Signal, 0.7),
            Duration = new Duration(TimeSpan.FromSeconds(1.4)),
            AutoReverse = true,
            RepeatBehavior = RepeatBehavior.Forever,
            EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut },
        };
        Storyboard.SetTarget(pulse, edge);
        Storyboard.SetTargetProperty(pulse, "Color");
        var story = new Storyboard { Children = { pulse } };
        box.Loaded += (_, _) => story.Begin();
        box.Unloaded += (_, _) => story.Stop();
    }

    static Windows.UI.Color WithAlpha(Windows.UI.Color c, double a) => Windows.UI.Color.FromArgb((byte)Math.Round(a * 255), c.R, c.G, c.B);

    static bool Inside<T>(DependencyObject from, DependencyObject until) where T : class
    {
        for (var at = from; at != null && at != until; at = VisualTreeHelper.GetParent(at))
            if (at is T) return true;
        return false;
    }
}

/// Boxes in as many equal columns as the width takes, each at least `MinWidth` wide.
sealed class Columns : Panel
{
    public new double MinWidth { get; set; } = 300;
    public double Spacing { get; set; }

    int Count(double width) => Math.Max(1, (int)((width + Spacing) / (MinWidth + Spacing)));
    double Width(double width, int n) => (width - Spacing * (n - 1)) / n;

    protected override Windows.Foundation.Size MeasureOverride(Windows.Foundation.Size available)
    {
        var total = double.IsInfinity(available.Width) ? MinWidth : available.Width;
        var n = Count(total);
        var w = Width(total, n);
        double height = 0, row = 0;
        for (var i = 0; i < Children.Count; i++)
        {
            Children[i].Measure(new Windows.Foundation.Size(w, double.PositiveInfinity));
            row = Math.Max(row, Children[i].DesiredSize.Height);
            if (i % n == n - 1 || i == Children.Count - 1) { height += row + (height > 0 ? Spacing : 0); row = 0; }
        }
        return new Windows.Foundation.Size(total, height);
    }

    protected override Windows.Foundation.Size ArrangeOverride(Windows.Foundation.Size final)
    {
        var n = Count(final.Width);
        var w = Width(final.Width, n);
        double y = 0, row = 0;
        for (var i = 0; i < Children.Count; i++)
        {
            var c = Children[i];
            c.Arrange(new Windows.Foundation.Rect((i % n) * (w + Spacing), y, w, c.DesiredSize.Height));
            row = Math.Max(row, c.DesiredSize.Height);
            if (i % n == n - 1) { y += row + Spacing; row = 0; }
        }
        return final;
    }
}
