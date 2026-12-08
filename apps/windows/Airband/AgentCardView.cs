// An agent's card, whole, as at the top of its chat (docs/design/ux.md, Agent cards; the Mac's AgentCard.swift):
// its badge, its name and what it is for, its state when it is not simply on, then where and how it runs, how its
// last run went and when the next is due, its team, and what it may decide, asks first and never does. Every word
// of it comes from the core (DeskAgentCard), so it says what the phone says.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_radio;

namespace Airband;

static class AgentCardView
{
    static readonly DeskAgentCardWords W = AirbandRadioMethods.AgentCardWords();

    /// What it shows, to draw it again only when that changes.
    public static string Shape(DeskAgentCard c, byte? colour) => string.Join("\u0001", c.Name, c.Badge, colour, c.Purpose, c.Tool, c.Computer, c.Team, c.Runs,
        c.LastRunLine, c.LastRun?.At, c.LastRun?.Said, c.NextRun, c.StateLine, c.ReportsTo, string.Join(",", c.Workers), string.Join(",", c.May), string.Join(",", c.Asks),
        string.Join(",", c.Never.Select(n => n.Says + n.Kept)));

    public static FrameworkElement Build(DeskAgentCard c, byte? colour)
    {
        var all = new StackPanel { Spacing = 10 };

        // who it is
        var head = new Grid { ColumnSpacing = 12 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var badge = Marks.Badge(c.Badge, colour, 44);
        badge.VerticalAlignment = VerticalAlignment.Top;
        head.Children.Add(badge);
        var who = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        who.Children.Add(new TextBlock { Text = c.Name, FontSize = 18, FontWeight = FontWeights.SemiBold, TextWrapping = TextWrapping.Wrap });
        if (c.Purpose is { } purpose) who.Children.Add(Soft(purpose, 13));
        Grid.SetColumn(who, 1);
        head.Children.Add(who);
        all.Children.Add(head);

        if (c.StateLine is { } state)
            all.Children.Add(new TextBlock { Text = state, FontSize = 13, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Ask), TextWrapping = TextWrapping.Wrap });

        // where and how it runs
        var facts = new Grid { ColumnSpacing = 14, RowSpacing = 4 };
        facts.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        facts.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        void Fact(string label, string? value)
        {
            if (string.IsNullOrWhiteSpace(value)) return;
            var row = facts.RowDefinitions.Count;
            facts.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            var l = Soft(label, 12);
            Grid.SetRow(l, row);
            facts.Children.Add(l);
            var v = new TextBlock { Text = value, FontSize = 13, TextWrapping = TextWrapping.Wrap };
            Grid.SetRow(v, row);
            Grid.SetColumn(v, 1);
            facts.Children.Add(v);
        }
        Fact(W.Tool, c.Tool);
        Fact(W.Place, string.Join(" · ", new[] { c.Computer, c.Team }.Where(s => !string.IsNullOrWhiteSpace(s))));
        Fact(W.Runs, c.Runs);
        if (c.LastRun is { } last) Fact(W.LastRun, string.Join(" · ", new[] { c.LastRunLine, AirbandRadioMethods.AgoWords(last.At) }.Where(s => !string.IsNullOrEmpty(s))));
        if (c.NextRun is { } next) Fact(W.NextRun, AirbandRadioMethods.UntilWords(next));
        Fact(W.ReportsTo, c.ReportsTo);
        Fact(W.Workers, string.Join(", ", c.Workers));
        if (facts.Children.Count > 0) all.Children.Add(facts);
        if (c.LastRun?.Said is { } said) all.Children.Add(Soft(said, 12));

        // what it may do
        Rules(all, W.May, c.May.Select(m => (m, false)));
        Rules(all, W.Asks, c.Asks.Select(a => (a, false)));
        Rules(all, W.Never, c.Never.Select(n => (n.Says, n.Kept)));

        return new Border
        {
            Child = all,
            Padding = new Thickness(16, 14, 16, 14),
            Margin = new Thickness(0, 4, 0, 12),
            CornerRadius = new CornerRadius(12),
            Background = Palette.Brush(Palette.Card),
            BorderBrush = Palette.Brush(Palette.Raised),
            BorderThickness = new Thickness(1),
        };
    }

    static void Rules(StackPanel all, string title, IEnumerable<(string says, bool kept)> lines)
    {
        var them = lines.ToList();
        if (them.Count == 0) return;
        var part = new StackPanel { Spacing = 2 };
        part.Children.Add(new TextBlock { Text = title, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Soft) });
        foreach (var (says, kept) in them)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            row.Children.Add(new TextBlock { Text = says, FontSize = 13, TextWrapping = TextWrapping.Wrap });
            if (kept)
            {
                var lockMark = new FontIcon { Glyph = "", FontSize = 11, Foreground = Palette.Brush(Palette.Soft), VerticalAlignment = VerticalAlignment.Center };
                Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(lockMark, W.Enforced);
                ToolTipService.SetToolTip(lockMark, W.Enforced);
                row.Children.Add(lockMark);
            }
            part.Children.Add(row);
        }
        all.Children.Add(part);
    }

    static TextBlock Soft(string text, double size) => new() { Text = text, FontSize = size, Foreground = Palette.Brush(Palette.Soft), TextWrapping = TextWrapping.Wrap };
}
