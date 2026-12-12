// What his agents say and do as it comes in, on a panel slid up over the chat from the line that says who is at
// work (the Mac's LivePanel.swift). The core keeps its lines (`view.live`, the last hundred) only while it is open;
// this draws them. A click on a line opens that agent's chat; a click on the dimmed chat, Escape, or the grabber
// pulled down closes it. With Windows' animation effects off (Settings, Accessibility, Visual effects) nothing in it
// moves by itself: it opens in place, new lines appear without rising, and it jumps to the newest.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using uniffi.airband_radio;
using Windows.System;

namespace Airband;

sealed class LivePanel : Grid
{
    readonly Radio radio;
    readonly Border panel;
    readonly TextBlock who = new() { FontSize = 13, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Soft), TextTrimming = TextTrimming.CharacterEllipsis, HorizontalAlignment = HorizontalAlignment.Center };
    readonly StackPanel lines = new() { Spacing = 2, Padding = new Thickness(10, 0, 10, 30) };
    readonly ScrollViewer scroll;
    readonly Button fresh;
    readonly Dictionary<string, FrameworkElement> drawn = [];
    /// The newest line is in view: a new one scrolls into view. Scrolled back, it waits under a pill instead.
    bool atEnd = true;
    public bool IsOpen { get; private set; }
    /// The lines there as it opened have been drawn: a line after them comes in rising, as on the Mac.
    bool settled;
    static readonly Windows.UI.ViewManagement.UISettings system = new();
    /// He turned Windows' animation effects off: nothing moves by itself.
    static bool Still => !system.AnimationsEnabled;

    public LivePanel(Radio radio)
    {
        this.radio = radio;
        Visibility = Visibility.Collapsed;
        var dim = new Border { Background = Palette.Brush(Microsoft.UI.Colors.Black, 0.4) };
        dim.Tapped += (_, _) => Show(false);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(dim, Radio.Feed.Close);
        Children.Add(dim);

        scroll = new ScrollViewer { Content = lines, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        scroll.ViewChanged += (_, _) =>
        {
            atEnd = scroll.VerticalOffset >= scroll.ScrollableHeight - 24;
            if (atEnd) fresh!.Visibility = Visibility.Collapsed;
        };
        var top = new StackPanel { Spacing = 8, Padding = new Thickness(0, 8, 0, 8), Background = Palette.Clear };
        top.Children.Add(new Border { Width = 36, Height = 5, CornerRadius = new CornerRadius(2.5), Background = Palette.Brush(Palette.Dim) });
        top.Children.Add(who);
        // pulled down, the panel goes
        top.ManipulationMode = ManipulationModes.TranslateY;
        top.ManipulationDelta += (_, e) => panel!.RenderTransform = new TranslateTransform { Y = Math.Max(0, e.Cumulative.Translation.Y) };
        top.ManipulationCompleted += (_, e) =>
        {
            if (e.Cumulative.Translation.Y > 90 || e.Velocities.Linear.Y > 1.2) Show(false);
            panel!.RenderTransform = null;
        };
        top.Tapped += (_, _) => Show(false);

        var inside = new Grid();
        inside.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        inside.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        inside.Children.Add(top);
        SetRow(scroll, 1);
        inside.Children.Add(scroll);

        var newWords = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        newWords.Children.Add(new FontIcon { Glyph = "", FontSize = 12 });
        newWords.Children.Add(new TextBlock { Text = Radio.Feed.NewLines, FontSize = 13, FontWeight = FontWeights.SemiBold });
        fresh = new Button { Content = newWords, Visibility = Visibility.Collapsed, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(0, 0, 0, 40), CornerRadius = new CornerRadius(15), MinHeight = 30, Background = Palette.Brush(Palette.Signal), Foreground = Palette.Brush(Palette.Ground), BorderThickness = new Thickness(0) };
        fresh.Click += (_, _) => { fresh.Visibility = Visibility.Collapsed; End(); };
        SetRow(fresh, 1);
        inside.Children.Add(fresh);

        panel = new Border
        {
            Child = inside,
            VerticalAlignment = VerticalAlignment.Bottom,
            CornerRadius = new CornerRadius(22, 22, 0, 0),
            Background = Palette.Brush(Palette.Card),
            BorderBrush = Palette.Brush(Palette.Raised),
            BorderThickness = new Thickness(1, 1, 1, 0),
        };
        Children.Add(panel);
        SizeChanged += (_, e) => panel.Height = e.NewSize.Height * 0.62;

        var escape = new KeyboardAccelerator { Key = VirtualKey.Escape };
        escape.Invoked += (_, e) => { Show(false); e.Handled = true; };
        KeyboardAccelerators.Add(escape);
    }

    /// Open or close it: the core keeps its lines only while it is up.
    public void Show(bool open)
    {
        if (open == IsOpen) return;
        IsOpen = open;
        Visibility = open ? Visibility.Visible : Visibility.Collapsed;
        if (open)
        {
            atEnd = true;
            settled = false;
            Focus(FocusState.Programmatic);
        }
        if (open && !Still)
        {
            var rise = new DoubleAnimation { From = 300, To = 0, Duration = TimeSpan.FromSeconds(0.3), EasingFunction = new ExponentialEase { EasingMode = EasingMode.EaseOut } };
            panel.RenderTransform = new TranslateTransform();
            Storyboard.SetTarget(rise, panel.RenderTransform);
            Storyboard.SetTargetProperty(rise, "Y");
            var story = new Storyboard();
            story.Children.Add(rise);
            story.Begin();
        }
        if (!open)
        {
            lines.Children.Clear();
            drawn.Clear();
        }
        radio.ShowLive(open);
    }

    public void Draw(DeskView view)
    {
        if (!IsOpen) return;
        who.Text = AirbandRadioMethods.WorkingWords(view.Working.Select(w => w.Callsign).ToArray(), (uint)view.Working.Sum(w => w.Subagents));
        var keep = view.Live.Select(i => i.Id).ToHashSet();
        foreach (var gone in drawn.Keys.Where(k => !keep.Contains(k)).ToList())
        {
            lines.Children.Remove(drawn[gone]);
            drawn.Remove(gone);
        }
        var added = false;
        foreach (var item in view.Live)
        {
            if (drawn.ContainsKey(item.Id)) continue;
            var row = Row(item);
            drawn[item.Id] = row;
            lines.Children.Add(row);
            if (settled && !Still) Rise(row);
            added = true;
        }
        settled = true;
        if (!added) return;
        if (atEnd) DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, End);
        else fresh.Visibility = Visibility.Visible;
    }

    void End()
    {
        scroll.UpdateLayout();
        scroll.ChangeView(null, scroll.ScrollableHeight, null, Still);
        atEnd = true;
    }

    /// A new line fades in rising a little, as the Mac's does.
    static void Rise(UIElement row)
    {
        var move = new TranslateTransform();
        row.RenderTransform = move;
        row.Opacity = 0;
        var ease = new QuadraticEase { EasingMode = EasingMode.EaseOut };
        var up = new DoubleAnimation { From = 6, To = 0, Duration = TimeSpan.FromSeconds(0.2), EasingFunction = ease };
        Storyboard.SetTarget(up, move);
        Storyboard.SetTargetProperty(up, "Y");
        var fade = new DoubleAnimation { From = 0, To = 1, Duration = TimeSpan.FromSeconds(0.2), EasingFunction = ease };
        Storyboard.SetTarget(fade, row);
        Storyboard.SetTargetProperty(fade, "Opacity");
        var story = new Storyboard();
        story.Children.Add(up);
        story.Children.Add(fade);
        story.Begin();
    }

    /// One line: the agent's badge, its name, what it said or is doing (up to eight lines), and when.
    FrameworkElement Row(LiveItem item)
    {
        var grid = new Grid { ColumnSpacing = 9, Padding = new Thickness(6, 7, 6, 7) };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var badge = Marks.Badge(item.Badge, item.Colour, 22);
        badge.VerticalAlignment = VerticalAlignment.Top;
        grid.Children.Add(badge);
        var colour = item.Kind switch
        {
            LiveKind.Doing => Palette.Brush(Palette.Quiet),
            LiveKind.Note => Palette.Brush(Palette.Soft, 0.75),
            LiveKind.NeedsYou => Palette.Brush(Palette.Ask),
            _ => Palette.Brush(Palette.Ink),
        };
        var text = new TextBlock { FontSize = 14, TextWrapping = TextWrapping.Wrap, MaxLines = 8, TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center };
        text.Inlines.Add(new Run { Text = item.Callsign, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Soft) });
        text.Inlines.Add(new Run { Text = "  " + item.Text, Foreground = colour });
        Grid.SetColumn(text, 1);
        grid.Children.Add(text);
        var at = new TextBlock { Text = DateTimeOffset.FromUnixTimeMilliseconds((long)item.At).ToLocalTime().ToString("t"), FontSize = 11, Foreground = Palette.Brush(Palette.Dim), VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 3, 0, 0) };
        Grid.SetColumn(at, 2);
        grid.Children.Add(at);
        var button = new Button { Content = grid, Padding = new Thickness(0), HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch, Background = Palette.Clear, BorderThickness = new Thickness(0), CornerRadius = new CornerRadius(10) };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, $"{item.Callsign}: {item.Text}");
        button.Click += (_, _) =>
        {
            radio.Look(radio.Member(item.Agent)?.team.Id, item.Agent);
            Show(false);
        };
        return button;
    }
}
