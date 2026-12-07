// The lists that open over the box he types in, as Commands.swift draws them on the Mac: the commands and skills of
// the agent his words go to while the box holds "/" and the start of a name (those of every agent in view, each
// with its agent, when his words go to no one agent), and the agents he can send to while the word he types starts
// with "@". The core decides what is offered and in what order (`view.commands`, `view.mentions`); this shows it
// in a popup over the box, worked with the mouse or with Up, Down, Enter, Tab and Esc.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using uniffi.airband_radio;
using Windows.System;

namespace Airband;

sealed partial class FeedPanel
{
    readonly Popup lists = new() { ShouldConstrainToRootBounds = true, DesiredPlacement = PopupPlacementMode.Top, IsLightDismissEnabled = false };
    readonly ListView offers = new() { SelectionMode = ListViewSelectionMode.Single, IsItemClickEnabled = true, MaxHeight = 5 * 54 + 8, Padding = new Thickness(0, 0, 0, 6) };
    readonly StackPanel listHead = new();
    /// What each row of the open list puts in the box, by its place.
    readonly List<Action> picks = [];
    /// What the open list shows, said as text: drawn again only when this changes.
    string listShape = "";
    /// He closed the list with Esc while the box held this: it stays closed until the box changes.
    string? dismissed;

    void ListSetup()
    {
        var inside = new StackPanel();
        inside.Children.Add(listHead);
        inside.Children.Add(offers);
        lists.Child = new Border { Child = inside, Background = Palette.Brush(Palette.Card), CornerRadius = new CornerRadius(14), BorderBrush = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(1), Margin = new Thickness(0, 0, 0, 6) };
        lists.PlacementTarget = box;
        offers.ItemContainerStyle = Plain();
        offers.ItemClick += (_, e) =>
        {
            var at = offers.Items.Cast<ListViewItem>().ToList().FindIndex(i => ReferenceEquals(i.Content, e.ClickedItem) || ReferenceEquals(i, e.ClickedItem));
            if (at >= 0 && at < picks.Count) picks[at]();
        };
        box.TextChanged += (_, _) => { if (dismissed != null && dismissed != box.Text) dismissed = null; };
        // the chat out of sight (the grid in its place): nothing of it floats over what is there
        RegisterPropertyChangedCallback(VisibilityProperty, (_, _) => { if (Visibility != Visibility.Visible) lists.IsOpen = false; });
        box.SizeChanged += (_, _) => ((FrameworkElement)lists.Child).Width = box.ActualWidth;
    }

    /// The keys, while a list is open over the box: Up and Down move through it, Enter and Tab pick, Esc closes.
    bool ListKey(KeyRoutedEventArgs e)
    {
        if (!lists.IsOpen || picks.Count == 0)
        {
            if (lists.IsOpen && e.Key == VirtualKey.Escape) { if (!BackFromAgents()) Dismiss(); e.Handled = true; return true; }
            return false;
        }
        switch (e.Key)
        {
            case VirtualKey.Down:
                offers.SelectedIndex = Math.Min(picks.Count - 1, offers.SelectedIndex + 1);
                break;
            case VirtualKey.Up:
                offers.SelectedIndex = Math.Max(0, offers.SelectedIndex - 1);
                break;
            case VirtualKey.Enter:
            case VirtualKey.Tab:
                picks[Math.Max(0, offers.SelectedIndex)]();
                break;
            case VirtualKey.Escape:
                // picking which agent runs a command: back to the commands (CommandPile.cs)
                if (!BackFromAgents()) Dismiss();
                break;
            default:
                return false;
        }
        if (offers.SelectedItem != null) offers.ScrollIntoView(offers.SelectedItem);
        e.Handled = true;
        return true;
    }

    void Dismiss()
    {
        dismissed = box.Text;
        lists.IsOpen = false;
    }

    /// A row of the list, named for a screen reader.
    static ListViewItem Offer(FrameworkElement row, string name)
    {
        var item = new ListViewItem { Content = row };
        AutomationName(item, name);
        return item;
    }

    /// Put what was picked in the box, the cursor at its end, and go on typing.
    void Insert(string text)
    {
        box.Text = text;
        box.SelectionStart = text.Length;
        box.Focus(FocusState.Programmatic);
    }

    void DrawLists(DeskView view)
    {
        var shape = view.Commands is { } c
            ? $"c|{c.Title}|{c.Note}|{c.Asking}|{c.TakeOver}|{(c.TakeOver is { } t ? radio.Member(t)?.agent.TakingOver?.ToString() : "")}|{string.Join(",", c.Items.Select(i => i.Name + i.Runs + i.Agent?.Id + i.Insert))}{PileShape()}"
            : view.Mentions is { } m ? $"m|{string.Join(",", m.Items.Select(i => i.Agent.Id + i.Insert))}" : "";
        var open = shape.Length > 0 && dismissed == null && Visibility == Visibility.Visible && XamlRoot != null;
        if (shape != listShape)
        {
            listShape = shape;
            listHead.Children.Clear();
            offers.Items.Clear();
            picks.Clear();
            if (view.Commands is { } commands) Commands(view, commands);
            else if (view.Mentions is { } mentions) Mentions(view, mentions);
            if (picks.Count > 0) offers.SelectedIndex = 0;
            offers.Visibility = picks.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        }
        if (open)
        {
            lists.XamlRoot = XamlRoot;
            ((FrameworkElement)lists.Child).Width = box.ActualWidth;
        }
        lists.IsOpen = open;
    }

    /// The commands: a heading, then a line in place of the list when there is nothing to pick (with Take over when
    /// that would make them run from here), then the list. A pick puts "/name " in the box; one of another agent's
    /// takes him to that agent, so his words go to it.
    void Commands(DeskView view, CommandsView list)
    {
        listHead.Children.Add(new TextBlock { Text = list.Title, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet), Margin = new Thickness(16, 10, 16, 4) });
        if (list.Asking && list.Items.Length == 0)
        {
            listHead.Children.Add(new ProgressRing { IsActive = true, Width = 20, Height = 20, Margin = new Thickness(0, 6, 0, 12) });
        }
        else if (list.Note is { } note)
        {
            var row = new Grid { ColumnSpacing = 12, Margin = new Thickness(16, 2, 16, 12) };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var agent = list.TakeOver is { } id ? radio.Member(id)?.agent : null;
            // while it is being taken over, that is what it says, and then why not if it was not
            row.Children.Add(new TextBlock { Text = TakingOverLine(agent) ?? note, FontSize = 14, Foreground = Palette.Brush(Palette.Soft), TextWrapping = TextWrapping.Wrap });
            if (agent != null && agent.TakingOver is not uniffi.airband_radio.DeskTakeOver.Taking)
            {
                var take = TakeOverButton(agent, 14);
                Grid.SetColumn(take, 1);
                row.Children.Add(take);
            }
            listHead.Children.Add(row);
        }
        // his words go to no one agent: a row a command of a team, with a pile of its agents (CommandPile.cs)
        if (PileRows(list)) return;
        foreach (var c in list.Items)
        {
            var top = new Grid { ColumnSpacing = 6 };
            top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            top.Children.Add(new TextBlock { Text = "/" + c.Name, FontSize = 15, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(c.Runs ? Palette.Ink : Palette.Soft) });
            if (c.Hint is { } hint)
            {
                var h = new TextBlock { Text = hint, FontSize = 13, Foreground = Palette.Brush(Palette.Quiet), TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center };
                Grid.SetColumn(h, 1);
                top.Children.Add(h);
            }
            FrameworkElement? right = null;
            if (c.Agent is { } a)
            {
                var tag = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 5 };
                tag.Children.Add(Marks.Badge(a.Badge, a.Colour, 16));
                tag.Children.Add(new TextBlock { Text = a.Callsign, FontSize = 12, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Soft), VerticalAlignment = VerticalAlignment.Center });
                right = tag;
            }
            else if (c.Kind is { } kind)
            {
                right = new TextBlock { Text = kind, FontSize = 12, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Quiet), VerticalAlignment = VerticalAlignment.Center };
            }
            if (right != null)
            {
                Grid.SetColumn(right, 2);
                top.Children.Add(right);
            }
            var rows = new StackPanel { Spacing = 1, Padding = new Thickness(16, 6, 16, 6) };
            rows.Children.Add(top);
            if (c.About.Length > 0) rows.Children.Add(new TextBlock { Text = c.About, FontSize = 12, Foreground = Palette.Brush(Palette.Soft), TextTrimming = TextTrimming.CharacterEllipsis });
            offers.Items.Add(Offer(rows, $"/{c.Name}{(c.About.Length > 0 ? ", " + c.About : "")}"));
            var picked = c;
            picks.Add(() =>
            {
                // one of another agent's: his words go to that agent now
                if (picked.Agent is { } to && to.Id != view.Composer.Agent) radio.Look(to.Room, to.Id);
                Insert(picked.Insert);
            });
        }
    }

    /// The agents whose names hold the "@" word he is typing: a pick puts its tag in the box, and he stays where
    /// he is; the tag sends his words to it.
    void Mentions(DeskView view, MentionsView list)
    {
        foreach (var m in list.Items)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10, Padding = new Thickness(16, 0, 16, 0), Height = 46 };
            row.Children.Add(Marks.Badge(m.Agent.Badge, m.Agent.Colour, 24));
            row.Children.Add(new TextBlock { Text = m.Agent.Callsign, FontSize = 15, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center });
            offers.Items.Add(Offer(row, AirbandRadioMethods.MentionLabel(m.Agent.Callsign)));
            var picked = m;
            picks.Add(() => Insert(picked.Insert));
        }
    }
}
