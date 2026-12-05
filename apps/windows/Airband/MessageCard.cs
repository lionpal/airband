// One line of the chat. An agent's: its badge, who and when, what it wrote, its pictures, files and links, and while
// it waits on him, the answers it offers. His: on the right, and where it stands. A click on an agent's line picks
// it: what he types next answers it.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media.Imaging;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class MessageCard
{
    /// What the line shows, said as text: drawn again only when this changes.
    public static string Shape(ChatMessage m, DeskWhole? whole, bool picked, DeskLatest? latest) =>
        string.Join("\u0001", m.Text, m.Open, m.Queued, m.HeldThere, m.Seen, m.Sending, m.Stalled, m.Long, m.From, m.ComputerName, m.Badge, m.Colour,
            string.Join("\u0002", m.Options), m.Recommended, m.Permission, m.Multiple, m.Pictures.Length, string.Join("\u0002", m.Pictures.Select(p => p.Id + p.OnPhone)),
            string.Join("\u0002", m.Files.Select(f => f.Name + f.Sent)), m.Links.Length, whole, picked, latest?.ReadAt, latest?.Sending, string.Join("\u0002", m.Marks.Select(AirbandRadioMethods.MarkWords)), AgentAnswers.Shape(m));

    public static FrameworkElement Build(Radio radio, ChatMessage m, DeskWhole? whole, bool picked, DeskLatest? latest, bool several) =>
        m.His ? His(radio, m, latest) : Theirs(radio, m, whole, picked, several);

    static FrameworkElement His(Radio radio, ChatMessage m, DeskLatest? latest)
    {
        var words = Radio.Wording;
        var column = new StackPanel { HorizontalAlignment = HorizontalAlignment.Right, MaxWidth = 560, Margin = new Thickness(80, 6, 4, 6), Spacing = 3 };
        var bubble = new Border { Background = Palette.Brush(Palette.Raised), CornerRadius = new CornerRadius(16), Padding = new Thickness(14, 9, 14, 9), HorizontalAlignment = HorizontalAlignment.Right };
        var inside = new StackPanel { Spacing = 6 };
        if (m.Text.Length > 0) inside.Children.Add(new TextBlock { Text = m.Text, TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true, FontSize = 14 });
        foreach (var f in m.Files) inside.Children.Add(File(f));
        bubble.Child = inside;
        // held: copy it, or send the same words to someone else (Outgoing.cs)
        bubble.ContextFlyout = Mine.Menu(radio, m);
        // who it went to, over it
        if (m.To.Length > 0)
        {
            var to = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, HorizontalAlignment = HorizontalAlignment.Right };
            if (m.Badge.Length > 0) to.Children.Add(Marks.Badge(m.Badge, m.Colour, 16));
            to.Children.Add(new TextBlock { Text = string.Join(", ", m.To), FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet) });
            column.Children.Add(to);
        }
        column.Children.Add(bubble);
        if (m.Queued)
        {
            // it waits until the agent stops what it is doing: until then he can take it back
            var back = new HyperlinkButton { Content = $"{words.WaitingTurn} · {words.TakeBack}", FontSize = 12, Padding = new Thickness(0), HorizontalAlignment = HorizontalAlignment.Right };
            back.Click += (_, _) => radio.Tell("It was not taken back.", () => radio.Desk.Unsend(m.Id));
            column.Children.Add(back);
        }
        if (m.HeldThere) column.Children.Add(Under(words.HeldThere, Palette.Quiet));
        // on its way, got there, and read by the agent, with the time it was
        if (latest != null)
            column.Children.Add(latest.Sending ? Under(words.Sending, Palette.Dim)
                : latest.ReadAt is { } read ? Under($"✓✓ {words.ReadAt} {Marks.Time(read)}", Palette.Signal)
                : Under($"✓ {words.Delivered}", Palette.Dim));
        if (m.Queued || m.HeldThere) bubble.Opacity = 0.6;
        return column;
    }

    static TextBlock Under(string text, Windows.UI.Color colour) => new() { Text = text, FontSize = 11, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(colour), HorizontalAlignment = HorizontalAlignment.Right };

    static FrameworkElement Theirs(Radio radio, ChatMessage m, DeskWhole? whole, bool picked, bool several)
    {
        var row = new Grid { ColumnSpacing = 12, Margin = new Thickness(4, 8, 40, 8) };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var badge = Marks.Badge(m.Badge, m.Colour, 30);
        badge.VerticalAlignment = VerticalAlignment.Top;
        badge.Margin = new Thickness(0, 2, 0, 0);
        row.Children.Add(badge);

        var column = new StackPanel { Spacing = 6 };
        var head = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        head.Children.Add(new TextBlock { Text = m.From, FontWeight = FontWeights.SemiBold, FontSize = 13 });
        if (several && m.ComputerName is { Length: > 0 } computer) head.Children.Add(new TextBlock { Text = computer, FontSize = 12, Opacity = 0.55 });
        head.Children.Add(new TextBlock { Text = Marks.Time(m.At), FontSize = 12, Opacity = 0.55 });
        foreach (var mark in m.Marks) head.Children.Add(new TextBlock { Text = AirbandRadioMethods.MarkWords(mark), FontSize = 12, Foreground = Palette.Brush(Palette.Quiet) });
        column.Children.Add(head);

        var text = whole is DeskWhole.Here here ? here.Text : m.Text;
        column.Children.Add(Prose.Block(text, 14, colour: m.NeedsYou || m.Open ? Palette.Ink : Palette.Soft));
        if (m.Long && whole is not DeskWhole.Here)
        {
            var more = new HyperlinkButton { Content = Radio.Wording.ShowAll, Padding = new Thickness(0), FontSize = 13, IsEnabled = whole is not DeskWhole.Loading };
            more.Click += (_, _) => radio.OpenWhole(m);
            column.Children.Add(more);
            if (whole is DeskWhole.Failed failed) column.Children.Add(new TextBlock { Text = failed.Why, FontSize = 12, Opacity = 0.6, TextWrapping = TextWrapping.Wrap });
        }
        if (m.Pictures.Length > 0) column.Children.Add(Pictures(radio, m));
        foreach (var f in m.Files) column.Children.Add(File(f));
        foreach (var link in m.Links) column.Children.Add(Link(link));
        if (m.Open) column.Children.Add(Answers.Row(radio, m, small: false));
        // read aloud, and answer aloud (ReadAloud.cs)
        ReadAloud.Offer(radio, m, row, column);

        Grid.SetColumn(column, 1);
        row.Children.Add(column);
        // waiting on him: the way to let it go unanswered, in its corner
        if (m.Open) { var ignore = AgentAnswers.Ignore(radio, m); Grid.SetColumn(ignore, 1); row.Children.Add(ignore); }

        // a question waiting on him stands out in amber; the line he picked to answer, in green
        var card = new Border
        {
            Child = row,
            CornerRadius = new CornerRadius(14),
            Padding = new Thickness(10, 4, 10, 4),
            Background = m.Open ? Palette.Brush(Palette.Field) : Palette.Clear,
            BorderThickness = new Thickness(picked || m.Open ? 1.5 : 0),
            BorderBrush = picked ? Palette.Brush(Palette.Signal, 0.8) : Palette.Brush(Palette.Ask, 0.45),
            Margin = new Thickness(0, 2, 0, 2),
        };
        card.Tapped += (_, e) =>
        {
            // a click on a button, a link or selected text is that, not a pick
            if (e.OriginalSource is FrameworkElement source && Inside<ButtonBase>(source, card)) return;
            radio.Pick(picked ? null : m.Id);
        };
        return card;
    }

    static bool Inside<T>(DependencyObject from, DependencyObject until) where T : class
    {
        for (var at = from; at != null && at != until; at = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetParent(at))
            if (at is T) return true;
        return false;
    }

    /// The pictures, fetched from his computer as they are drawn: the core keeps each in a file.
    static FrameworkElement Pictures(Radio radio, ChatMessage m)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        foreach (var p in m.Pictures.Take(4))
        {
            var height = Math.Min(220.0, p.Height == 0 ? 160 : p.Height);
            var width = p.Height == 0 ? 220 : Math.Min(360.0, height * p.Width / p.Height);
            var image = new Image { Width = width, Height = height, Stretch = Microsoft.UI.Xaml.Media.Stretch.UniformToFill };
            var frame = new Border { Width = width, Height = height, CornerRadius = new CornerRadius(10), Background = Palette.Brush(Palette.Raised), Child = image };
            row.Children.Add(frame);
            Load(radio, m.Id, p, image);
        }
        return row;
    }

    static async void Load(Radio radio, string message, ChatPicture p, Image image)
    {
        var path = p.OnPhone ?? await radio.Picture(message, p.Id);
        if (path is null || !System.IO.File.Exists(path)) return;
        image.Source = new BitmapImage(new Uri(path));
        ToolTipService.SetToolTip(image, Path.GetFileName(path));
    }

    static FrameworkElement File(ChatFile f)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, Padding = new Thickness(10, 6, 12, 6), Background = Palette.Brush(Palette.Field), CornerRadius = new CornerRadius(10), HorizontalAlignment = HorizontalAlignment.Left };
        row.Children.Add(new FontIcon { Glyph = "", FontSize = 14 });
        row.Children.Add(new TextBlock { Text = f.Name, FontSize = 13, VerticalAlignment = VerticalAlignment.Center });
        row.Children.Add(new TextBlock { Text = f.Sent is { } sent and < 1 ? $"{sent:P0}" : Size(f.Bytes), FontSize = 12, Opacity = 0.6, VerticalAlignment = VerticalAlignment.Center });
        return row;
    }

    static string Size(ulong bytes) => bytes switch
    {
        < 1_000 => $"{bytes} bytes",
        < 1_000_000 => $"{bytes / 1_000.0:0.#} KB",
        < 1_000_000_000 => $"{bytes / 1_000_000.0:0.#} MB",
        _ => $"{bytes / 1_000_000_000.0:0.##} GB",
    };

    static FrameworkElement Link(ChatLink link)
    {
        var words = new StackPanel { Spacing = 1 };
        words.Children.Add(new TextBlock { Text = link.Title.Length > 0 ? link.Title : link.Address, FontSize = 13, FontWeight = FontWeights.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis });
        words.Children.Add(new TextBlock { Text = string.Join(" · ", new[] { link.Kind, link.Host }.Where(s => s.Length > 0)), FontSize = 12, Opacity = 0.6 });
        var button = new HyperlinkButton { Content = words, HorizontalAlignment = HorizontalAlignment.Left, Padding = new Thickness(10, 6, 12, 6) };
        if (Uri.TryCreate(link.Address, UriKind.Absolute, out var uri)) button.NavigateUri = uri;
        return button;
    }
}

/// The answers a question offers, as the core gives them (`answer_buttons`): each sent with one click, Allow and the
/// one the agent recommends in green. One that takes several answers has each to mark, then Send.
static class Answers
{
    public static FrameworkElement Row(Radio radio, ChatMessage m, bool small)
    {
        // an answer from here would not count: each takes the agent over first
        if (AgentAnswers.Apart(radio, m, small) is { } apart) return apart;
        var buttons = AirbandRadioMethods.AnswerButtons(m.Permission, m.Options, m.Recommended);
        var panel = new StackPanel { Spacing = 6, Margin = new Thickness(0, 4, 0, 2) };
        if (m.Multiple)
        {
            var boxes = new List<(CheckBox box, uint at)>();
            foreach (var b in buttons)
                if (b.Tapped is Tapped.Option o)
                {
                    var box = new CheckBox { Content = b.Words, MinWidth = 0 };
                    boxes.Add((box, o.Index));
                    panel.Children.Add(box);
                }
            var send = new Button { Content = "Send", Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
            send.Click += (_, _) => radio.PickSeveral(m, boxes.Where(b => b.box.IsChecked == true).Select(b => b.at).ToArray());
            panel.Children.Add(send);
            return panel;
        }
        var row = new WrapRow { Spacing = 6 };
        foreach (var b in buttons)
        {
            // the small "your call" that hands the decision back stays in the chat; the grid's boxes are too small
            if (small && b.Tapped is Tapped.YourCall) continue;
            var green = b.Tapped is Tapped.Allow || b.Recommended;
            var button = new Button
            {
                Content = b.Words,
                FontSize = small ? 12 : 14,
                Padding = small ? new Thickness(10, 3, 10, 4) : new Thickness(14, 6, 14, 7),
                CornerRadius = new CornerRadius(small ? 13 : 16),
            };
            if (green) button.Style = (Style)Application.Current.Resources["AccentButtonStyle"];
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, b.Recommended ? b.Words + ", recommended" : b.Words);
            var tapped = b.Tapped;
            button.Click += (_, _) => radio.Tap(m, tapped);
            row.Children.Add(button);
        }
        panel.Children.Add(row);
        return panel;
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
