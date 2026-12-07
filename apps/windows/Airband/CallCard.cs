// A call an agent asks leave to make, drawn as the call itself (the core's `ChatCall`), never what it was given
// as JSON: a message to another agent as a line between agents (writer, arrow, reader, then its words), files
// sent to him as themselves, airband's other tools as a sentence, and any other tool as its title over its
// arguments in short rows, folded past a few. Drawn in place of the line's text; every word on it is the core's.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_radio;

namespace Airband;

static class CallCard
{
    /// Calls whose rows he opened past the fold, by line id: kept while the line is drawn again.
    public static readonly HashSet<string> Opened = [];

    /// What the card shows, said as text, for the line's shape: drawn again only when this changes.
    public static string Shape(ChatMessage m) => m.Call is { } c ? $"{c.Said}|{c.Title}|{c.Rows.Length}|{Opened.Contains(m.Id)}" : "";

    /// The card for the call `c` that line `m` asks to make. `open`: the line is a question still waiting on him,
    /// drawn larger.
    public static FrameworkElement Build(Radio radio, ChatMessage m, ChatCall c, bool open)
    {
        var column = new StackPanel { Spacing = 8 };
        // what it wants, and while it waits the question; once over, how it ended
        column.Children.Add(new TextBlock { Text = c.Said, FontSize = open ? 17 : 15, FontWeight = open ? FontWeights.SemiBold : FontWeights.Normal, Foreground = Palette.Brush(open ? Palette.Ink : Palette.Soft), TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true });

        var inner = new StackPanel { Spacing = 6 };
        // the tool, by its server and name
        var title = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        title.Children.Add(new FontIcon { Glyph = "", FontSize = 12, Foreground = Palette.Brush(Palette.Quiet), VerticalAlignment = VerticalAlignment.Center });
        title.Children.Add(new TextBlock { Text = c.Title, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet), VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis });
        inner.Children.Add(title);

        // a message to another agent: the agent that asked, the arrow, the one it would go to
        if (c.Reader is { } reader)
        {
            var ends = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            ends.Children.Add(LineHead.Who(radio, m.Writer));
            ends.Children.Add(LineHead.Arrow());
            ends.Children.Add(LineHead.Who(radio, reader));
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(ends, $"{LineHead.Spoken(radio, m.Writer)} to {LineHead.Spoken(radio, reader)}");
            inner.Children.Add(ends);
        }
        if (c.Sentence is { } sentence)
            inner.Children.Add(new TextBlock { Text = sentence, FontSize = 15, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Ink), TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true });
        if (c.Text is { } words)
            inner.Children.Add(Prose.Block(words, 15, 0, Palette.Ink));
        if (c.Files.Length > 0)
        {
            var files = new WrapRow { Spacing = 6 };
            foreach (var name in c.Files)
            {
                var chip = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
                chip.Children.Add(new FontIcon { Glyph = "", FontSize = 13, Foreground = Palette.Brush(Palette.Soft) });
                chip.Children.Add(new TextBlock { Text = name, FontSize = 13, Foreground = Palette.Brush(Palette.Ink) });
                files.Children.Add(new Border { Child = chip, Padding = new Thickness(10, 5, 10, 5), CornerRadius = new CornerRadius(12), Background = Palette.Brush(Palette.Raised) });
            }
            inner.Children.Add(files);
        }
        if (c.Rows.Length > 0) inner.Children.Add(Rows(m, c));

        column.Children.Add(new Border { Child = inner, Padding = new Thickness(12, 9, 12, 10), CornerRadius = new CornerRadius(14), Background = Palette.Brush(Palette.Field), BorderBrush = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(1) });
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(column, $"{c.Said} {c.Title}");
        return column;
    }

    /// Its arguments, a key and its value cut to a line in each row, folded past the core's count with the way to
    /// see the rest under them.
    static FrameworkElement Rows(ChatMessage m, ChatCall c)
    {
        var opened = Opened.Contains(m.Id);
        var shown = opened ? c.Rows : c.Rows.Take((int)c.Folded).ToArray();
        var grid = new Grid { ColumnSpacing = 12, RowSpacing = 3 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        for (var i = 0; i < shown.Length; i++)
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            var key = new TextBlock { Text = shown[i].Key, FontSize = 13, Foreground = Palette.Brush(Palette.Quiet), FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas") };
            var value = new TextBlock { Text = shown[i].Value, FontSize = 13, Foreground = Palette.Brush(Palette.Ink), TextTrimming = TextTrimming.CharacterEllipsis, MaxLines = 1, IsTextSelectionEnabled = true, FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas") };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(value, $"{shown[i].Key}: {shown[i].Value}");
            Grid.SetRow(key, i);
            Grid.SetRow(value, i);
            Grid.SetColumn(value, 1);
            grid.Children.Add(key);
            grid.Children.Add(value);
        }
        if (c.Rows.Length <= (int)c.Folded) return grid;
        var panel = new StackPanel { Spacing = 4 };
        panel.Children.Add(grid);
        var toggle = new HyperlinkButton { Content = opened ? Radio.Wording.ShowLess : Radio.Wording.ShowAll, Padding = new Thickness(0), FontSize = 13 };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(toggle, opened ? Radio.Wording.ShowLess : Radio.Wording.ShowAll);
        toggle.Click += (_, _) => LineState.Toggle(Opened, m.Id);
        panel.Children.Add(toggle);
        return panel;
    }
}
