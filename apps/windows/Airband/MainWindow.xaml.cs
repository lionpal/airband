// The window: what the desk's view says, drawn. His teams and their agents down the left, kept in the order the
// core gives them (`listed`), and beside them the chat of what he picked or the grid of everyone at work.
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.System;

namespace Airband;

public sealed partial class MainWindow : Window
{
    readonly Radio radio;
    readonly FeedPanel feed;
    readonly AgentGridPanel grid;
    readonly PairingPanel pairing;
    /// The navigation list is being set to what the desk says: its selection is not his.
    bool drawingNav;
    /// The list's shape (each team's id and agents' ids) as last built: rebuilt only when it changes.
    string navShape = "";
    bool asking;

    internal MainWindow(Radio radio)
    {
        this.radio = radio;
        InitializeComponent();
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(TitleBar);
        // as short as Windows draws a title bar, its buttons too: the chat starts right under it
        AppWindow.TitleBar.PreferredHeightOption = Microsoft.UI.Windowing.TitleBarHeightOption.Standard;
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "airband.ico"));
        FirstSize();
        // development only: pictures of the window drawn by the app itself (DevShot.cs)
        DevShot.Hook(Root);
        // Leave the demo is one of the list's own footer items, so the list closed to its icons shows its icon whole
        LeaveDemoItem.Tapped += LeaveDemoTapped;
        Nav.FooterMenuItems.Insert(0, LeaveDemoItem);
        PlusesFollowPane();
        if (AppWindow.Presenter is OverlappedPresenter window)
        {
            // the list and a chat that keeps a phone's width at least
            window.PreferredMinimumWidth = 720;
            window.PreferredMinimumHeight = 520;
        }

        feed = new FeedPanel(radio);
        grid = new AgentGridPanel(radio, agent =>
        {
            radio.Look(radio.Member(agent)?.team.Id, agent);
            GridShown.On = false;
        });
        pairing = new PairingPanel(radio);
        Body.Children.Add(feed);
        Body.Children.Add(grid);
        PairingHost.Children.Add(pairing);

        Keys();
        TitleKeys();
        KeepRunning();
        SetUpSettings();
        CheckForUpdate();
        SetUpJoin();
        Activated += (_, e) => radio.SetFront(e.WindowActivationState != WindowActivationState.Deactivated);
        radio.Changed += Draw;
        radio.Problem += Tell;
        GridShown.Changed += Draw;
        Closed += (_, _) => { radio.Changed -= Draw; radio.Problem -= Tell; GridShown.Changed -= Draw; };
        Draw();
    }

    /// Brought forward: opened again, or a notification clicked.
    public void Forward()
    {
        // development only: a copy being driven while he uses the computer stays behind what he is doing
        if (Environment.GetEnvironmentVariable("AIRBAND_DEV_BEHIND") is { Length: > 0 }) return;
        AppWindow.Show();
        if (AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } window) window.Restore();
        Activate();
    }

    /// The window's keys, as the Mac's menus have them: the grid, everyone, and sending.
    void Keys()
    {
        void Key(VirtualKey key, Action act)
        {
            var accelerator = new KeyboardAccelerator { Key = key, Modifiers = VirtualKeyModifiers.Control };
            accelerator.Invoked += (_, e) => { act(); e.Handled = true; };
            Root.KeyboardAccelerators.Add(accelerator);
        }
        Key(VirtualKey.G, () => { if (radio.View?.Paired == true) { CloseSettings(); GridShown.On = !GridShown.On; } });
        Key(VirtualKey.Number0, () => { if (radio.View?.Paired == true) { CloseSettings(); radio.Look(); GridShown.On = false; } });
        AgentKeys(Key);
        // Talk, as the Mac's Option-Space (FeedVoice.cs)
        Root.KeyboardAccelerators.Add(feed.TalkKey());
        Root.KeyboardAcceleratorPlacementMode = KeyboardAcceleratorPlacementMode.Hidden;
    }

    void Draw()
    {
        if (radio.View is not { } view) return;
        var paired = view.Paired;
        Nav.Visibility = paired ? Visibility.Visible : Visibility.Collapsed;
        PairingHost.Visibility = paired ? Visibility.Collapsed : Visibility.Visible;
        pairing.Draw(view);
        DrawSettings(view);
        DrawTitle(view);
        if (!paired) return;

        DrawNav(view);
        DrawHeader(view);
        DrawAgents(view);
        DrawReach(view);
        DrawTray(view);
        var showGrid = GridShown.On;
        GridButton.IsChecked = showGrid;
        ToolTipService.SetToolTip(GridButton, (showGrid ? Radio.Wording.ShowChat : Radio.Wording.ShowGrid) + " (Ctrl+G)");
        feed.Visibility = showGrid || SettingsOn ? Visibility.Collapsed : Visibility.Visible;
        grid.Visibility = showGrid && !SettingsOn ? Visibility.Visible : Visibility.Collapsed;
        if (showGrid) grid.Draw(view); else feed.Draw(view);
        LeaveDemoItem.Visibility = view.Demo ? Visibility.Visible : Visibility.Collapsed;
        if (view.Stopping is { } stopping && !asking) AskStop(stopping);
    }

    // The list down the left: everyone, then each team with its agents under it.

    void DrawNav(DeskView view)
    {
        var shape = string.Join(";", view.Listed.Select(r => r.Id + ":" + string.Join(",", r.Members.Select(m => m.Id))));
        drawingNav = true;
        if (shape != navShape)
        {
            navShape = shape;
            var open = Nav.MenuItems.OfType<NavigationViewItem>().Where(i => i.IsExpanded).Select(i => i.Tag).OfType<string>().ToHashSet();
            Nav.MenuItems.Clear();
            Nav.MenuItems.Add(new NavigationViewItem { Tag = "everyone", Icon = new FontIcon { Glyph = "" } });
            Nav.MenuItems.Add(new NavigationViewItemSeparator());
            foreach (var room in view.Listed)
            {
                var team = new NavigationViewItem { Tag = "room:" + room.Id, IsExpanded = open.Count == 0 || open.Contains("room:" + room.Id) };
                // an agent dragged onto another team moves there (MainWindow+Drag.cs)
                var id = room.Id;
                DropOn(team, () => id);
                foreach (var m in room.Members)
                {
                    var row = new NavigationViewItem { Tag = "agent:" + m.Id };
                    Draggable(row, m.Id);
                    team.MenuItems.Add(row);
                }
                Nav.MenuItems.Add(team);
            }
        }
        // what each says, every time: names, states and counts change without the list's shape changing
        foreach (var item in Nav.MenuItems.OfType<NavigationViewItem>())
        {
            var tag = (string)item.Tag;
            if (tag == "everyone")
            {
                item.Content = "Everyone";
                item.InfoBadge = Count(view.Unread);
                continue;
            }
            var room = view.Listed.First(r => "room:" + r.Id == tag);
            DrawTeamItem(item, room);
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(item, room.Name);
            item.InfoBadge = item.IsExpanded ? null : Count(room.Unread);
            foreach (var child in item.MenuItems.OfType<NavigationViewItem>())
            {
                var m = room.Members.First(x => "agent:" + x.Id == (string)child.Tag);
                DrawAgentItem(child, m, room);
                child.InfoBadge = Count(m.Unread);
            }
        }
        Nav.SelectedItem = SettingsOn ? Nav.SettingsItem : Selected(view.Focus);
        drawingNav = false;
    }

    static InfoBadge? Count(uint n) => Badges.Count(n);

    static FrameworkElement TeamRow(DeskRoom room)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        row.Children.Add(new Border { Width = 4, Height = 16, CornerRadius = new CornerRadius(2), Background = Palette.Brush(Palette.Team(room.Colour)) });
        row.Children.Add(new TextBlock { Text = room.Name, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center });
        row.Children.Add(Marks.Dot(room.State, room.Working));
        return row;
    }

    NavigationViewItem? Selected(DeskFocus focus)
    {
        var want = focus.Agent is { } a ? "agent:" + a : focus.Room is { } r ? "room:" + r : "everyone";
        foreach (var item in Nav.MenuItems.OfType<NavigationViewItem>())
        {
            if ((string)item.Tag == want) return item;
            foreach (var child in item.MenuItems.OfType<NavigationViewItem>())
                if ((string)child.Tag == want) return child;
        }
        return null;
    }

    void NavSelected(NavigationView sender, NavigationViewSelectionChangedEventArgs e)
    {
        if (drawingNav) return;
        if (e.IsSettingsSelected) { OpenSettings(); return; }
        if (e.SelectedItem is not NavigationViewItem { Tag: string tag }) return;
        JustSelected(tag);
        CloseSettings();
        if (tag.StartsWith("agent:")) radio.Look(radio.Member(tag[6..])?.team.Id, tag[6..]);
        else if (tag.StartsWith("room:")) radio.Look(tag[5..]);
        else radio.Look();
        GridShown.On = false;
    }

    // The top: what he is looking at, and the way to stop the agent he is looking at alone.

    void DrawHeader(DeskView view)
    {
        if (view.Focus.Agent is { } agent && radio.Member(agent) is { } found)
        {
            var (m, team) = found;
            HeaderTitle.Text = m.Callsign;
            HeaderLine.Text = string.Join(" · ", new[] { team.Name, m.ToolName, m.Model, m.Doing ?? "" }.Where(s => !string.IsNullOrEmpty(s)));
        }
        else if (view.Focus.Room is { } room && view.Rooms.FirstOrDefault(r => r.Id == room) is { } r)
        {
            HeaderTitle.Text = r.Name;
            HeaderLine.Text = r.Doing ?? $"{r.Agents} agent{(r.Agents == 1 ? "" : "s")}";
        }
        else
        {
            HeaderTitle.Text = GridShown.On ? "At work" : "Everyone";
            HeaderLine.Text = AirbandRadioMethods.WaitingWords((uint)view.Rooms.SelectMany(x => x.Members).Count(x => x.State == AgentState.Asking));
        }
        StopButton.Visibility = view.Stoppable is null || GridShown.On ? Visibility.Collapsed : Visibility.Visible;
    }

    void StopClicked(object sender, RoutedEventArgs e)
    {
        if (radio.View?.Stoppable is not { } agent) return;
        radio.Desk.AskStop(agent.Id);
        radio.Refresh();
    }

    async void AskStop(DeskStopAsk stopping)
    {
        asking = true;
        var dialog = new ContentDialog { XamlRoot = Root.XamlRoot, Title = stopping.Title, Content = stopping.Line, PrimaryButtonText = "Stop", CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Close };
        var answer = await dialog.ShowAsync();
        asking = false;
        if (answer == ContentDialogResult.Primary) radio.Tell("It did not stop.", radio.Desk.ConfirmStop);
        else { radio.Desk.CancelStop(); radio.Refresh(); }
    }

    // Computers that cannot be reached: a small sign by the logo while some can be, the banner when none can.

    void DrawReach(DeskView view)
    {
        var all = view.Unreachable is DeskUnreachable.AllAway && !view.Connecting;
        UnreachableBar.IsOpen = all;
        UnreachableBar.Message = view.CannotReach;
    }

    void TryAgainClicked(object sender, RoutedEventArgs e) => radio.Reconnect();

    // Something he must be told: it goes by itself after a few seconds.

    void Tell(string text)
    {
        ProblemBar.Message = text;
        ProblemBar.IsOpen = true;
        var timer = DispatcherQueue.CreateTimer();
        timer.Interval = TimeSpan.FromSeconds(6);
        timer.IsRepeating = false;
        timer.Tick += (_, _) => { if (ProblemBar.Message == text) ProblemBar.IsOpen = false; };
        timer.Start();
    }

    void GridClicked(object sender, RoutedEventArgs e) => GridShown.On = GridButton.IsChecked == true;
    readonly NavigationViewItem LeaveDemoItem = new() { Content = "Leave the demo", Icon = new FontIcon { Glyph = "" }, SelectsOnInvoked = false, Visibility = Visibility.Collapsed };

    void LeaveDemoTapped(object sender, TappedRoutedEventArgs e) => radio.LeaveDemo();
}
