// The commands over the box when his words go to no one agent: one row a command of a team, with the badges of the
// agents that have it overlapping in a pile and the team's name beside them (the core's `command_rows`). A row of
// one agent fills the box for it at once; a row of several asks first which of them runs it (`command_agents`), in
// the same popup, worked with the same keys, Esc going back to the commands. Inside one agent's chat none of this
// is drawn: the list is that agent's own (ComposerLists.cs).
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_radio;

namespace Airband;

sealed partial class FeedPanel
{
    /// The row he picked whose agents he is picking from, and what the box held then: a change to the box lets go.
    DeskCommandRow? choosing;
    string choosingAt = "";

    /// What of the two steps is open, for the list's shape: the commands, or the agents of one of them.
    string PileShape()
    {
        if (choosing != null && box.Text != choosingAt) choosing = null;
        return choosing is { } row ? $"|which|{row.Name}|{row.Room}" : "";
    }

    /// Esc while he is picking an agent: back to the commands. False when there is nothing to go back from.
    bool BackFromAgents()
    {
        if (choosing == null) return false;
        choosing = null;
        RedrawList();
        return true;
    }

    void RedrawList()
    {
        listShape = "";
        if (radio.View is { } view) DrawLists(DevSamples.With(view));
        box.Focus(FocusState.Programmatic);
    }

    /// Draw the commands as rows of a pile and a team, or the agents of the row he picked. False when the list is
    /// one agent's: then it is drawn as ever.
    bool PileRows(CommandsView list)
    {
        var rows = radio.Desk.CommandRows();
        if (rows == null) { choosing = null; return false; }
        if (choosing is { } picked && rows.FirstOrDefault(r => r.Name == picked.Name && r.Room == picked.Room) is { } now)
        {
            var agents = radio.Desk.CommandAgents(now);
            if (agents.Length > 0) { Agents(now, agents); return true; }
        }
        choosing = null;
        foreach (var row in rows) PileRow(row);
        return true;
    }

    void PileRow(DeskCommandRow c)
    {
        var top = new Grid { ColumnSpacing = 6 };
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        top.Children.Add(new TextBlock { Text = "/" + c.Name, FontSize = 15, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Ink) });
        if (c.Hint is { } hint)
        {
            var h = new TextBlock { Text = hint, FontSize = 13, Foreground = Palette.Brush(Palette.Quiet), TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center };
            Grid.SetColumn(h, 1);
            top.Children.Add(h);
        }
        var tag = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        tag.Children.Add(Pile(c.Agents, 16, 11));
        tag.Children.Add(new TextBlock { Text = c.Team, FontSize = 12, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Soft), VerticalAlignment = VerticalAlignment.Center });
        Grid.SetColumn(tag, 2);
        top.Children.Add(tag);
        var rows = new StackPanel { Spacing = 1, Padding = new Thickness(16, 6, 16, 6) };
        rows.Children.Add(top);
        if (c.About.Length > 0) rows.Children.Add(new TextBlock { Text = c.About, FontSize = 12, Foreground = Palette.Brush(Palette.Soft), TextTrimming = TextTrimming.CharacterEllipsis });
        offers.Items.Add(Offer(rows, $"/{c.Name}, {c.Team}: {string.Join(", ", c.Agents.Select(a => a.Callsign))}{(c.About.Length > 0 ? ", " + c.About : "")}"));
        var row = c;
        picks.Add(() =>
        {
            if (radio.Desk.CommandAgents(row).Length == 0) { Insert(radio.Desk.PickCommand(row, null)); return; }
            // several have it: which of them runs it is the next step
            (choosing, choosingAt) = (row, box.Text);
            RedrawList();
        });
    }

    /// The second step: the agents of the row he picked, each with its computer when they are on different ones.
    void Agents(DeskCommandRow row, DeskCommandAgent[] agents)
    {
        listHead.Children.Clear();
        listHead.Children.Add(new TextBlock { Text = row.Which, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet), Margin = new Thickness(16, 10, 16, 4) });
        foreach (var a in agents)
        {
            var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10, Padding = new Thickness(16, 0, 16, 0), Height = 46 };
            line.Children.Add(Marks.Badge(a.Agent.Badge, a.Agent.Colour, 24));
            line.Children.Add(new TextBlock { Text = a.Agent.Callsign, FontSize = 15, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center });
            if (a.Computer is { } computer) line.Children.Add(new TextBlock { Text = computer, FontSize = 13, Foreground = Palette.Brush(Palette.Quiet), VerticalAlignment = VerticalAlignment.Center });
            offers.Items.Add(Offer(line, a.Computer is { } c ? $"{a.Agent.Callsign}, {c}" : a.Agent.Callsign));
            var to = a.Agent.Id;
            picks.Add(() =>
            {
                choosing = null;
                Insert(radio.Desk.PickCommand(row, to));
            });
        }
    }

    /// Agents' badges overlapping, each ringed in the list's own colour so the one under it shows its edge.
    static FrameworkElement Pile(AgentPick[] agents, double size, double step)
    {
        var pile = new Canvas { Height = size, Width = size + step * Math.Max(0, agents.Length - 1), VerticalAlignment = VerticalAlignment.Center };
        var i = 0;
        foreach (var a in agents)
        {
            var badge = Marks.Badge(a.Badge, a.Colour, size);
            badge.BorderBrush = Palette.Brush(Palette.Card);
            badge.BorderThickness = new Thickness(1.5);
            Canvas.SetLeft(badge, i++ * step);
            pile.Children.Add(badge);
        }
        return pile;
    }
}
