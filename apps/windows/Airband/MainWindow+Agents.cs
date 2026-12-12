// The window's part in starting, managing and taking over agents, as on the Mac (AgentsMenu.swift, AgentMenu.swift,
// FeedView+Top.swift): each agent's row in the list with what it runs on, its pin, its task ring, its tool and
// computer, and its menu (right-click, or the "…" that shows on it); a "+" at the end of each team's row and its
// menu (Rename team); New agent (Ctrl+N), the agents he put away and the ones he hid at the foot of the list; at the
// top of one agent's chat its own menu in place of Stop; Poke; the agents he pinned, on the view of everyone; and the
// way to start one when there are none.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.System;

namespace Airband;

public sealed partial class MainWindow
{
    static DeskAgentWords AW => Radio.AgentWording;
    AgentActions? agentActions;
    AgentActions Actions => agentActions ??= new AgentActions(radio, () => Root.XamlRoot);

    /// Each row of the list as last drawn, by what it showed: drawn again only when that changes, so a menu
    /// opened from it stays open while the chat moves.
    readonly Dictionary<NavigationViewItem, string> rowShapes = [];

    /// The list closed to its icons shows no team's "+", and open shows them again
    void PlusesFollowPane()
    {
        Nav.PaneClosing += (_, _) => ShowPluses(false);
        Nav.PaneOpening += (_, _) => ShowPluses(true);
    }

    void ShowPluses(bool show)
    {
        // each team row's "+" is the button in its second column, found on the rows as they are now
        foreach (var team in Nav.MenuItems.OfType<NavigationViewItem>())
            if (team.Content is Grid row)
                foreach (var plus in row.Children.OfType<Button>().Where(b => Grid.GetColumn(b) == 1))
                    plus.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
    }

    AppBarButton? agentMenuButton;
    AppBarElementContainer? pokeHolder;
    Button? pokeButton;
    bool pokedNow;
    DeskPoking? pokingWas;
    StackPanel? pinnedRow;
    string pinnedShape = "";
    NavigationViewItem? newAgentItem;
    NavigationViewItem? archivedItem;
    string archivedShape = "";
    NavigationViewItem? hiddenItem;
    string hiddenShape = "";

    /// Ctrl+N: a new agent, as Command-N on the Mac.
    void AgentKeys(Action<VirtualKey, Action> key)
    {
        key(VirtualKey.N, OpenNewAgent);
        // and from the button of everyone's chat while there is no agent yet (FeedTop.cs)
        FeedPanel.NewAgentWanted = _ => OpenNewAgent();
    }

    void OpenNewAgent()
    {
        if (radio.View?.Paired == true) NewAgentDialog.Open(radio, Actions);
    }

    // Rows of the list.

    /// A team's row: its colour, name and dot, then the "+" for a new agent in it; right-click for its menu.
    void DrawTeamItem(NavigationViewItem item, DeskRoom room)
    {
        var online = radio.View?.Online == true;
        var shape = string.Join("\u0001", room.Name, room.Colour, room.State, room.Working, online, radio.OnlyTool?.Id, string.Join(",", radio.UsedTools.Select(t => t.Id)));
        if (rowShapes.TryGetValue(item, out var was) && was == shape) return;
        rowShapes[item] = shape;
        var row = new Grid { ColumnSpacing = 4 };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.Children.Add(TeamRow(room));
        if (online)
        {
            var plus = Actions.PlusFor(room);
            Grid.SetColumn(plus, 1);
            // with the list closed to its icons, a row's "+" is all that would show of it: it waits for the list to open
            plus.Visibility = Nav.IsPaneOpen ? Visibility.Visible : Visibility.Collapsed;
            row.Children.Add(plus);
        }
        item.Content = row;
        var id = room.Id;
        item.ContextFlyout = Live(() => radio.View?.Rooms.FirstOrDefault(r => r.Id == id) is { } now ? Actions.TeamMenu(now) : null);
    }

    /// An agent's row: its badge and name with what it runs on underneath (or, while it works, what it is doing),
    /// its dot, then its pin, task ring, tool and computer, and the "…" for its menu, which shows on the row he
    /// points at. Right-click opens the same menu.
    void DrawAgentItem(NavigationViewItem item, DeskMember m, DeskRoom room)
    {
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(item, string.Join(", ", new[] { m.Callsign, m.Effort, m.Terminal ? AW.Terminal : "", AirbandRadioMethods.SpokenState(m.State) }.Where(s => s.Length > 0)));
        var doing = AirbandRadioMethods.TakingOverLine(m.TakingOver) ?? m.Doing;
        var station = m.Station is { } s ? radio.View?.Stations.FirstOrDefault(c => c.Id == s) : null;
        var shape = string.Join("\u0001", m.Callsign, m.Badge, room.Colour, m.State, m.Model, m.Effort, m.Terminal, doing, m.Question, m.Pinned, m.Harness, m.ToolName, m.AgentCard.Name, m.AgentCard.Runs, m.AgentCard.Purpose, station?.Picture, station?.Name,
            string.Join("\u0002", m.Tasks.Select(t => t.Title + t.Status)), m.Renames, m.Archives, m.Ends, m.CanStop, m.GivesBack, m.Held, string.Join(",", m.MoveTo), m.CannotMove);
        if (rowShapes.TryGetValue(item, out var was) && was == shape) return;
        rowShapes[item] = shape;

        // the list's own indent under its team and its gutter on the right are given to the name: a narrow pane
        // has little room for it
        item.Resources["NavigationViewItemContentPresenterMargin"] = new Thickness(0, -1, 0, -1);
        var row = new Grid { ColumnSpacing = 6, Margin = new Thickness(-12, 0, -12, 0) };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.Children.Add(Marks.Badge(m.Badge, room.Colour, 20));

        // the name, and one line under it: the model and how hard it thinks, or what it is doing, in green, while it works
        var card = m.AgentCard;
        var words = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        words.Children.Add(new TextBlock { Text = card.Name, TextTrimming = TextTrimming.CharacterEllipsis });
        // an agent defined in memory says when it runs, as its card does; a session, what it runs on
        var engine = card.Runs ?? string.Join(" · ", new[] { m.Effort, m.Terminal ? AW.Terminal : "" }.Where(x => x.Length > 0));
        var lead = card.Runs == null && m.Model.Length > 0 ? m.Model + (doing != null || engine.Length > 0 ? " · " : "") : "";
        if (lead.Length > 0 || engine.Length > 0 || doing != null)
        {
            var under = new TextBlock { MaxLines = 1, FontSize = 11, TextTrimming = TextTrimming.CharacterEllipsis, Foreground = Palette.Brush(Palette.Quiet) };
            under.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = lead });
            under.Inlines.Add(doing != null
                ? new Microsoft.UI.Xaml.Documents.Run { Text = doing, Foreground = Palette.Brush(Palette.Signal, 0.9) }
                : new Microsoft.UI.Xaml.Documents.Run { Text = engine });
            words.Children.Add(under);
        }
        Grid.SetColumn(words, 1);
        row.Children.Add(words);

        var end = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 0, VerticalAlignment = VerticalAlignment.Center };
        // the dot, then the tool and computer close to it, the "…", and the pin at the far right
        var dot = Marks.Dot(m.State);
        end.Children.Add(dot);
        if (AgentMarks.Tasks(m.Tasks) is { } tasks) end.Children.Add(tasks);
        var marks = AgentMarks.For(radio, m);
        end.Children.Add(marks);
        var pin = AgentMarks.PinToggle(radio, m);
        pin.Padding = new Thickness(4, 4, 4, 4);
        var more = new Button { Content = new FontIcon { Glyph = "", FontSize = 12 }, Padding = new Thickness(4, 4, 4, 4), Background = Palette.Clear, BorderThickness = new Thickness(0), Margin = new Thickness(2, 0, 0, 0) };
        var said = AirbandRadioMethods.AgentNamed(m.Callsign).Menu;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(more, said);
        ToolTipService.SetToolTip(more, said);
        var id = m.Id;
        more.Flyout = Live(() => radio.Member(id) is { } now ? Actions.RowMenu(now.agent) : null);
        end.Children.Add(more);
        end.Children.Add(pin);
        // the pin (unless pinned) and the "…" show on the row he points at, as a Windows list's own buttons do;
        // still there to a screen reader and to the keyboard
        // they take the place of the tool and computer while shown, so the name keeps its room the rest of the time
        void Shown(bool on)
        {
            more.Opacity = on ? 1 : 0;
            more.Width = on ? double.NaN : 0;
            pin.Opacity = on || m.Pinned ? 1 : 0;
            pin.Width = on || m.Pinned ? double.NaN : 0;
            marks.Visibility = on ? Visibility.Collapsed : Visibility.Visible;
        }
        Shown(false);
        row.PointerEntered += (_, _) => Shown(true);
        row.PointerExited += (_, _) => Shown(false);
        more.GotFocus += (_, _) => Shown(true);
        pin.GotFocus += (_, _) => Shown(true);
        more.LostFocus += (_, _) => Shown(false);
        pin.LostFocus += (_, _) => Shown(false);
        Grid.SetColumn(end, 2);
        row.Children.Add(end);
        row.Background = Palette.Clear;
        if (string.IsNullOrEmpty(m.Question) && doing != null)
            ToolTipService.SetToolTip(words, new TextBlock { Text = doing, MaxLines = 8, MaxWidth = 360, TextWrapping = TextWrapping.Wrap, TextTrimming = TextTrimming.CharacterEllipsis });
        else
            ToolTipService.SetToolTip(words, string.IsNullOrEmpty(m.Question) ? card.Purpose ?? AirbandRadioMethods.SpokenState(m.State) : m.Question);

        item.Content = row;
        item.ContextFlyout = Live(() => radio.Member(id) is { } now ? Actions.RowMenu(now.agent) : null);
    }

    /// A menu made fresh from what the desk says each time it opens: never one of a moment ago.
    static MenuFlyout Live(Func<MenuFlyout?> build)
    {
        var menu = new MenuFlyout();
        menu.Opening += (_, _) =>
        {
            menu.Items.Clear();
            if (build() is not { } now) return;
            var items = now.Items.ToList();
            now.Items.Clear();
            foreach (var i in items) menu.Items.Add(i);
        };
        return menu;
    }

    // Everything else: drawn with the rest of the window.

    void DrawAgents(DeskView view)
    {
        foreach (var gone in rowShapes.Keys.Where(i => i.Parent == null && !Nav.MenuItems.Contains(i) && !Nav.MenuItems.OfType<NavigationViewItem>().Any(t => t.MenuItems.Contains(i))).ToList()) rowShapes.Remove(gone);
        DrawChatMenu(view);
        DrawPoke(view);
        DrawPinned(view);
        DrawFoot(DevSamples.Listed(view));
    }

    /// The menu at the top of one agent's chat, the core's, in place of Stop (which is in it); at the top of a
    /// team's, the team's menu (its name, its colour and a new agent in it), as the Mac's chip of the team.
    MenuFlyout? HeaderMenu()
    {
        if (radio.View?.AgentMenu is { } menu) return Actions.ChatMenu(menu);
        if (radio.View is { TeamMenu: { } team } v && v.Rooms.FirstOrDefault(r => r.Id == team.Room) is { } room) return Actions.TeamMenu(team, room);
        return null;
    }

    void DrawChatMenu(DeskView view)
    {
        if (agentMenuButton == null)
        {
            agentMenuButton = new AppBarButton { Icon = new FontIcon { Glyph = "" }, LabelPosition = CommandBarLabelPosition.Collapsed };
            agentMenuButton.Flyout = Live(HeaderMenu);
            HeaderBar.PrimaryCommands.Insert(0, agentMenuButton);
            // the header itself, as the Mac's chip of the agent: a click or a right-click opens the same menu
            {
                var head = HeaderWords;
                head.ContextFlyout = Live(HeaderMenu);
                head.Tapped += (_, _) =>
                {
                    if (radio.View is { } v && (v.AgentMenu != null || v.TeamMenu != null)) head.ContextFlyout.ShowAt(head);
                };
            }
        }
        var shown = view.AgentMenu is { } m && !GridShown.On && radio.Member(m.Agent) is { } found ? found.agent : null;
        agentMenuButton.Visibility = (view.AgentMenu != null || view.TeamMenu != null) && !GridShown.On ? Visibility.Visible : Visibility.Collapsed;
        var name = AirbandRadioMethods.AgentNamed(shown?.Callsign ?? HeaderTitle.Text).Menu;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(agentMenuButton, name);
        ToolTipService.SetToolTip(agentMenuButton, name);
        if (view.AgentMenu != null) StopButton.Visibility = Visibility.Collapsed;
    }

    /// Poke: set going again whoever has stopped without finishing, with their badges in it. Faint until someone
    /// has; a spinner while it goes, a tick for a moment once it went, and why not when it did not.
    void DrawPoke(DeskView view)
    {
        if (pokeButton == null)
        {
            pokeButton = new Button { MinHeight = 32, Padding = new Thickness(10, 4, 14, 4), VerticalAlignment = VerticalAlignment.Center };
            ToolTipService.SetToolTip(pokeButton, AW.PokeHint);
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetHelpText(pokeButton, AW.PokeHint);
            pokeButton.Click += (_, _) => radio.Poke();
            pokeHolder = new AppBarElementContainer { Content = pokeButton, VerticalContentAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 6, 0) };
            HeaderBar.PrimaryCommands.Insert(0, pokeHolder);
        }
        if (!Equals(view.Poking, pokingWas))
        {
            if (view.Poking is DeskPoking.Done && pokingWas is not DeskPoking.Done)
            {
                pokedNow = true;
                var timer = DispatcherQueue.CreateTimer();
                timer.Interval = TimeSpan.FromSeconds(1.5);
                timer.IsRepeating = false;
                timer.Tick += (_, _) => { pokedNow = false; if (radio.View is { } v) DrawPoke(v); };
                timer.Start();
            }
            if (view.Poking is DeskPoking.Failed failed) Tell(string.Join(" ", failed.Why));
            pokingWas = view.Poking;
        }
        pokeHolder!.Visibility = view.Online && !GridShown.On ? Visibility.Visible : Visibility.Collapsed;
        var none = view.Poked.Length == 0;
        var sending = view.Poking is DeskPoking.Sending;
        var inside = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        if (!none && !pokedNow) inside.Children.Add(Pile(view.Poked, 3, 12, 20));
        if (sending) inside.Children.Add(new ProgressRing { IsActive = true, Width = 14, Height = 14 });
        else if (pokedNow) inside.Children.Add(new FontIcon { Glyph = "", FontSize = 13, Foreground = Palette.Brush(Palette.Signal) });
        inside.Children.Add(new TextBlock { Text = pokedNow ? AW.Poked : AW.Poke, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center });
        pokeButton.Content = inside;
        pokeButton.IsEnabled = !none && !sending;
        pokeButton.Opacity = none && !pokedNow ? 0.4 : 1;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(pokeButton, none ? AW.Poke : AW.Poke + " " + string.Join(", ", view.Poked.Select(w => w.Callsign)));
    }

    /// Agents' badges, overlapping, each ringed in what is behind it: the first `most`, then how many more.
    static FrameworkElement Pile(DeskWorker[] agents, int most, double step, double size)
    {
        var pile = new Canvas { Height = size, Width = size + step * (Math.Min(agents.Length, most + (agents.Length > most ? 1 : 0)) - 1) };
        var i = 0;
        foreach (var a in agents.Take(most))
        {
            var badge = Marks.Badge(a.Badge, a.Colour, size);
            badge.BorderBrush = Palette.Brush(Palette.Raised);
            badge.BorderThickness = new Thickness(1.5);
            Canvas.SetLeft(badge, i++ * step);
            pile.Children.Add(badge);
        }
        if (agents.Length > most)
        {
            var more = new Border { Height = size, MinWidth = size, CornerRadius = new CornerRadius(size * 0.3), Background = Palette.Brush(Palette.Raised), Child = new TextBlock { Text = $"+{agents.Length - most}", FontSize = size / 2, FontWeight = FontWeights.Bold, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center } };
            Canvas.SetLeft(more, i * step);
            pile.Children.Add(more);
        }
        return pile;
    }

    /// The agents he pinned, under the title on the view of everyone (the core gives none elsewhere).
    void DrawPinned(DeskView view)
    {
        if (pinnedRow == null)
        {
            pinnedRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, Margin = new Thickness(-2, 6, 0, 0) };
            HeaderWords.Children.Add(pinnedRow);
        }
        var pins = GridShown.On ? [] : view.Pinned;
        var shape = string.Join(";", pins.Select(p => $"{p.Agent}|{p.Badge}|{p.Colour}|{p.State}|{p.Unread}|{p.Callsign}"));
        pinnedRow.Visibility = pins.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        if (shape == pinnedShape) return;
        pinnedShape = shape;
        pinnedRow.Children.Clear();
        foreach (var pin in pins) pinnedRow.Children.Add(AgentMarks.Pinned(radio, pin));
    }

    /// The foot of the list: New agent while a computer can be reached, and the agents he put away, faded and
    /// closed until he opens them.
    void DrawFoot(DeskView view)
    {
        if (newAgentItem == null)
        {
            // in the list's own foot, so the keyboard and a screen reader reach them as they reach the rest
            newAgentItem = new NavigationViewItem { Content = AW.NewAgent, Icon = new FontIcon { Glyph = "" }, SelectsOnInvoked = false };
            ToolTipService.SetToolTip(newAgentItem, AW.NewAgent + " (Ctrl+N)");
            archivedItem = new NavigationViewItem { Icon = new FontIcon { Glyph = "" }, SelectsOnInvoked = false, Opacity = 0.7 };
            Nav.FooterMenuItems.Add(newAgentItem);
            Nav.FooterMenuItems.Add(archivedItem);
            // the ones he hid, apart from those: not followed at all, still running
            hiddenItem = new NavigationViewItem { Icon = new FontIcon { Glyph = "" }, SelectsOnInvoked = false, Opacity = 0.7 };
            Nav.FooterMenuItems.Add(hiddenItem);
            Nav.ItemInvoked += (_, e) =>
            {
                if (ReferenceEquals(e.InvokedItemContainer, newAgentItem)) OpenNewAgent();
                else if (e.InvokedItemContainer is NavigationViewItem { Tag: string tag } && tag.StartsWith("remove-all:")) RemoveAll(tag == "remove-all:hidden");
            };
        }
        newAgentItem.Visibility = view.Online ? Visibility.Visible : Visibility.Collapsed;
        archivedShape = Apart(archivedItem!, view.Archived, AW.Archived, AW.Unarchive, "", id => radio.Archive(id, false), archivedShape);
        hiddenShape = Apart(hiddenItem!, view.Hidden, AW.Hidden, AW.Show, "", id => radio.Hide(id, false), hiddenShape);
    }

    /// One list of agents kept apart at the foot, faded, with how many: closed until he opens it, each a row that
    /// opens its chat (its tag is an agent's, as in the list above) and whose right-click brings it back. Drawn
    /// again only when who is in it changes; the shape it was drawn for is given back.
    string Apart(NavigationViewItem list, DeskArchived[] agents, string title, string back, string glyph, Action<string> bring, string was)
    {
        list.Visibility = agents.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        list.Content = $"{title}  {agents.Length}";
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(list, $"{title}, {agents.Length}");
        var shape = string.Join(";", agents.Select(a => $"{a.Id}|{a.Callsign}|{a.Badge}"));
        if (shape == was) return was;
        list.MenuItems.Clear();
        foreach (var a in agents)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, Opacity = 0.8 };
            row.Children.Add(Marks.Badge(a.Badge, null, 20));
            row.Children.Add(new TextBlock { Text = a.Callsign, VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis });
            var item = new NavigationViewItem { Content = row, Tag = "agent:" + a.Id };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(item, a.Callsign);
            var id = a.Id;
            var menu = new MenuFlyout();
            var again = new MenuFlyoutItem { Text = back, Icon = new FontIcon { Glyph = glyph } };
            again.Click += (_, _) => bring(id);
            menu.Items.Add(again);
            var remove = new MenuFlyoutItem { Text = "Remove", Icon = new FontIcon { Glyph = "\uE74D" } };
            remove.Click += (_, _) => radio.Remove(id);
            menu.Items.Add(remove);
            item.ContextFlyout = list == hiddenItem
                ? Live(() => radio.Desk.HiddenAgentMenu(id) is { } hidden ? Actions.ChatMenu(hidden) : null)
                : menu;
            list.MenuItems.Add(item);
        }
        // at the foot of the list: forget every one in it, asked first
        var hidden = list == hiddenItem;
        // invoked as the list's other items are (Nav.ItemInvoked), so the keyboard and a screen reader reach it too
        var all = new NavigationViewItem { Content = new TextBlock { Text = "Remove all", Foreground = Palette.Brush(Palette.Ask), FontSize = 13 }, SelectsOnInvoked = false, Tag = hidden ? "remove-all:hidden" : "remove-all:archived" };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(all, "Remove all");
        list.MenuItems.Add(all);
        return shape;
    }

    /// Forget every archived chat, or every hidden one, once he says so.
    async void RemoveAll(bool hidden)
    {
        var sure = new ContentDialog { Title = hidden ? "Remove every hidden chat?" : "Remove every archived chat?", PrimaryButtonText = "Remove all", CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Close };
        if (await Actions.Show(sure) == ContentDialogResult.Primary) radio.RemoveAll(hidden);
    }
}
