// An agent's card, whole, as at the top of its chat (docs/design/ux.md, Agent cards; the design canvas Charles
// approved): its badge large in its team's colour, its name and what it is for; what it is working on and has done
// lately; then the computer it is on drawn as its picture, how often it runs (or its tool), its team, and how it is
// doing. For an agent defined in memory, how it works below: what it decides alone, asks first and never does. Every
// word comes from the core (DeskAgentCard), so it says what the phone says.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class AgentCardView
{
    static readonly DeskAgentCardWords W = AirbandRadioMethods.AgentCardWords();

    /// What it shows, to draw it again only when that changes.
    public static string Shape(DeskAgentCard c, byte? colour, AgentState state, ComputerPicture? picture) => string.Join("\u0001", c.Name, c.Badge, colour, state, picture, c.Purpose, c.WorkingOn, c.Lately,
        c.Tool, c.Computer, c.Team, c.Runs, c.StateLine, string.Join(",", c.Workers), string.Join(",", c.May), string.Join(",", c.Asks), string.Join(",", c.Never.Select(n => n.Says + n.Kept)));

    public static FrameworkElement Build(DeskAgentCard c, byte? colour, AgentState state, ComputerPicture? picture, string? doing = null)
    {
        var all = new StackPanel { Spacing = 14 };

        // who it is
        var head = new Grid { ColumnSpacing = 16 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.Children.Add(Marks.Badge(c.Badge, colour, 64));
        var who = new StackPanel { Spacing = 3, VerticalAlignment = VerticalAlignment.Center };
        who.Children.Add(new TextBlock { Text = c.Name, FontSize = 22, FontWeight = FontWeights.Bold, TextWrapping = TextWrapping.Wrap });
        if (c.Purpose is { } purpose) who.Children.Add(Words(purpose, 13, Palette.Soft));
        Grid.SetColumn(who, 1);
        head.Children.Add(who);
        all.Children.Add(head);

        // what it is doing, in plain words: what it does right now in green, as in the agents list
        if (c.WorkingOn != null || c.Lately != null || !string.IsNullOrEmpty(doing))
        {
            var now = new StackPanel { Spacing = 4 };
            if (!string.IsNullOrEmpty(doing)) now.Children.Add(new TextBlock { Text = doing, FontSize = 13, MaxLines = 1, TextTrimming = TextTrimming.CharacterEllipsis, Foreground = Palette.Brush(Palette.Signal, 0.9) });
            if (c.WorkingOn is { } working) now.Children.Add(Said(W.WorkingOn, working));
            if (c.Lately is { } lately) now.Children.Add(Said(W.Lately, lately));
            all.Children.Add(new Border { Child = now, Padding = new Thickness(12, 10, 12, 10), CornerRadius = new CornerRadius(14), Background = Palette.Brush(Palette.Raised, 0.6) });
        }

        // where and how it is doing
        var foot = new Grid();
        foot.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        foot.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var where = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 14, VerticalAlignment = VerticalAlignment.Center };
        if (c.Computer is { } computer)
        {
            var on = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            on.Children.Add(new FontIcon { Glyph = picture is { } p ? AgentMarks.Glyph(p) : "", FontSize = 13, Foreground = Palette.Brush(Palette.Soft) });
            on.Children.Add(Words(computer, 12, Palette.Soft));
            where.Children.Add(on);
        }
        if ((c.Runs ?? ToolOnly(c.Tool)) is { } how) where.Children.Add(Words(how, 12, Palette.Soft));
        if (c.Team is { } team)
        {
            var in_ = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            in_.Children.Add(new Border { Width = 9, Height = 9, CornerRadius = new CornerRadius(2.5), Background = Palette.Brush(Palette.Team(colour)), VerticalAlignment = VerticalAlignment.Center });
            in_.Children.Add(Words(team, 12, Palette.Soft));
            where.Children.Add(in_);
        }
        foot.Children.Add(where);
        var (word, tone) = c.StateLine is { } line ? (line, Palette.Ask) : (AirbandRadioMethods.SpokenState(state), Tone(state));
        var how_ = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, VerticalAlignment = VerticalAlignment.Center };
        how_.Children.Add(new Border { Width = 8, Height = 8, CornerRadius = new CornerRadius(4), Background = Palette.Brush(tone), VerticalAlignment = VerticalAlignment.Center });
        // said as a word on its own, so it starts with a capital
        if (word.Length > 0) word = char.ToUpper(word[0]) + word[1..];
        how_.Children.Add(new TextBlock { Text = word, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(tone) });
        Grid.SetColumn(how_, 1);
        foot.Children.Add(how_);
        all.Children.Add(foot);

        // how it works, for an agent defined in memory
        if (c.May.Length + c.Asks.Length + c.Never.Length > 0 || c.Workers.Length > 0)
        {
            var rules = new Grid { ColumnSpacing = 16 };
            var parts = new List<FrameworkElement>();
            if (Rules(W.May, c.May.Select(m => (m, false)), Palette.Ink) is { } may) parts.Add(may);
            if (Rules(W.Asks, c.Asks.Select(a => (a, false)), Palette.Ask) is { } asks) parts.Add(asks);
            if (Rules(W.Never, c.Never.Select(n => (n.Says, n.Kept)), Palette.Ink) is { } never) parts.Add(never);
            if (c.Workers.Length > 0) parts.Add(Rules(W.Workers, c.Workers.Select(w => (w, false)), Palette.Ink)!);
            for (var i = 0; i < parts.Count; i++)
            {
                rules.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                Grid.SetColumn(parts[i], i);
                rules.Children.Add(parts[i]);
            }
            all.Children.Add(new Border { Child = rules, BorderBrush = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(0, 1, 0, 0), Padding = new Thickness(0, 12, 0, 0) });
        }

        return new Border
        {
            Child = all,
            Padding = new Thickness(18, 16, 18, 16),
            Margin = new Thickness(0, 4, 0, 12),
            CornerRadius = new CornerRadius(20),
            Background = Palette.Brush(Palette.Card),
            BorderBrush = Palette.Brush(Palette.Raised),
            BorderThickness = new Thickness(1),
        };
    }

    /// A session's tool, without its model: the card says no model names.
    static string? ToolOnly(string tool) => tool.Split(" · ").FirstOrDefault() is { Length: > 0 } t ? t : null;

    static Windows.UI.Color Tone(AgentState state) => state switch
    {
        AgentState.Working => Palette.Signal,
        AgentState.Asking => Palette.Ask,
        _ => Palette.Quiet,
    };

    static TextBlock Said(string label, string text)
    {
        var line = new TextBlock { FontSize = 13, TextWrapping = TextWrapping.Wrap, Foreground = Palette.Brush(Palette.Ink) };
        line.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = label + " ", Foreground = Palette.Brush(Palette.Quiet) });
        line.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = text });
        return line;
    }

    static StackPanel? Rules(string title, IEnumerable<(string says, bool kept)> lines, Windows.UI.Color tone)
    {
        var them = lines.ToList();
        if (them.Count == 0) return null;
        var part = new StackPanel { Spacing = 3 };
        part.Children.Add(new TextBlock { Text = title, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(tone) });
        foreach (var (says, kept) in them)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            row.Children.Add(Words(says, 12, Palette.Soft));
            if (kept)
            {
                var lockMark = new FontIcon { Glyph = "", FontSize = 10, Foreground = Palette.Brush(Palette.Soft), VerticalAlignment = VerticalAlignment.Center };
                Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(lockMark, W.Enforced);
                ToolTipService.SetToolTip(lockMark, W.Enforced);
                row.Children.Add(lockMark);
            }
            part.Children.Add(row);
        }
        return part;
    }

    static TextBlock Words(string text, double size, Windows.UI.Color colour) => new() { Text = text, FontSize = size, Foreground = Palette.Brush(colour), TextWrapping = TextWrapping.Wrap };
}
