// An agent's menu and a team's, as the Mac's AgentMenu.swift and AgentsMenu.swift have them, and the questions they
// put before doing something (TakeOver.swift). On an agent's row in the list (right-click, or its "…" button) the
// menu is drawn from what the core says of the agent (`DeskMember`); at the top of one agent's chat, from the menu
// the core builds for it (`DeskAgentMenu`): Stop, each setting, Rename, Move to, Take over, Give back, Pin, Archive,
// Hide, End. Moving to another of his computers (AgentsMenu.swift on the phone) asks first whether its work goes
// too. Every question is a ContentDialog, one at a time.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.ApplicationModel.DataTransfer;

namespace Airband;

sealed class AgentActions(Radio radio, Func<XamlRoot> root)
{
    static DeskAgentWords W => Radio.AgentWording;
    /// A dialog is open: the window shows one at a time.
    static bool open;

    /// A dialog, shown when no other is: what he answered, or nothing when it could not be shown.
    public async Task<ContentDialogResult?> Show(ContentDialog dialog)
    {
        if (open) return null;
        open = true;
        try
        {
            dialog.XamlRoot = root();
            return await dialog.ShowAsync();
        }
        finally { open = false; }
    }

    static MenuFlyoutItem Item(string text, string glyph, Action act, bool enabled = true)
    {
        var item = new MenuFlyoutItem { Text = text, IsEnabled = enabled };
        if (glyph.Length > 0) item.Icon = new FontIcon { Glyph = glyph };
        item.Click += (_, _) => act();
        return item;
    }
    /// A line of the menu that only says something: why it cannot be moved, why a setting cannot change.
    static MenuFlyoutItem Note(string text) => new() { Text = text, IsEnabled = false };

    // The agent's menu on its row in the list: from what the core says it can do.

    public MenuFlyout RowMenu(DeskMember agent)
    {
        var menu = new MenuFlyout();
        var id = agent.Id;
        menu.Items.Add(Item(agent.Pinned ? W.Unpin : W.Pin, agent.Pinned ? "" : "", () => radio.Pin(id, !agent.Pinned)));
        if (agent.Renames) menu.Items.Add(Item(W.Rename, "", () => Rename(agent)));
        var others = (radio.View?.Rooms ?? []).Where(r => agent.MoveTo.Contains(r.Id)).ToList();
        foreach (var other in others)
        {
            var room = other.Id;
            menu.Items.Add(Item(AirbandRadioMethods.MoveToTeam(other.Name), "", () => radio.MoveAgent(id, new DeskTeamPick.Room(room))));
        }
        if (agent.CannotMove.Length > 0) menu.Items.Add(Note(agent.CannotMove));
        // its whole session to another of his computers, asked first: one line each, or a submenu past two
        var computers = DevSamples.Computers(agent);
        if (computers.Length > 2)
        {
            var sub = new MenuFlyoutSubItem { Text = W.MoveTo, Icon = new FontIcon { Glyph = "" } };
            foreach (var c in computers) sub.Items.Add(ComputerItem(agent, c, c.Name));
            menu.Items.Add(sub);
        }
        else foreach (var c in computers) menu.Items.Add(ComputerItem(agent, c, MoveWords(agent, c).Item));
        menu.Items.Add(Item(W.NewTeam, "", () => MoveToNewTeam(agent)));
        if (!agent.Held && agent.TakingOver is not DeskTakeOver.Taking) menu.Items.Add(Item(W.TakeOverFromTerminal, "", () => TakeOver(agent)));
        if (agent.CanStop) menu.Items.Add(Item(W.StopDoing, "", () => radio.Stop(id)));
        if (agent.GivesBack) menu.Items.Add(Item(W.GiveBack, "", () => GiveBack(id)));
        if (agent.Archives || agent.Ends) menu.Items.Add(new MenuFlyoutSeparator());
        if (agent.Archives)
        {
            menu.Items.Add(Item(W.Archive, "", () => radio.Archive(id, true)));
            // beside Archive, as on the phone: not followed at all, and never ended
            menu.Items.Add(Item(W.Hide, "", () => radio.Hide(id, true)));
        }
        if (agent.Ends) menu.Items.Add(Item(W.EndAgent, "", () => End(agent.Id, agent.Callsign)));
        return menu;
    }

    // The menu at the top of one agent's chat: the core's, item by item.

    public MenuFlyout ChatMenu(DeskAgentMenu built)
    {
        var menu = new MenuFlyout();
        var id = built.Agent;
        DeskMember? Agent() => radio.Member(id)?.agent;
        foreach (var item in built.Items)
        {
            switch (item)
            {
                case DeskMenuItem.Stop:
                    menu.Items.Add(Item(W.Stop, "", () => radio.Stop(id)));
                    break;
                case DeskMenuItem.CreateAgent:
                    menu.Items.Add(Item(W.CreateAgent, "", () => radio.CreateAgentFrom(id)));
                    break;
                case DeskMenuItem.Setting s:
                    menu.Items.Add(Setting(id, s.SettingValue));
                    break;
                case DeskMenuItem.Rename:
                    menu.Items.Add(Item(W.Rename, "", () => { if (Agent() is { } a) Rename(a); }));
                    break;
                case DeskMenuItem.Move:
                    menu.Items.Add(MoveTo(Agent()));
                    break;
                case DeskMenuItem.TakeOver:
                    menu.Items.Add(Item(W.TakeOver, "", () => { if (Agent() is { } a) TakeOver(a); }));
                    break;
                case DeskMenuItem.GiveBack:
                    menu.Items.Add(Item(W.GiveBack, "", () => GiveBack(id)));
                    break;
                case DeskMenuItem.Pin:
                    menu.Items.Add(Item(W.Pin, "", () => radio.Pin(id, true)));
                    break;
                case DeskMenuItem.Unpin:
                    menu.Items.Add(Item(W.Unpin, "", () => radio.Pin(id, false)));
                    break;
                case DeskMenuItem.Archive:
                    menu.Items.Add(Item(W.Archive, "", () => radio.Archive(id, true)));
                    break;
                case DeskMenuItem.Unarchive:
                    menu.Items.Add(Item(W.Unarchive, "", () => radio.Archive(id, false)));
                    break;
                case DeskMenuItem.Hide:
                    menu.Items.Add(Item(W.Hide, "", () => radio.Hide(id, true)));
                    break;
                case DeskMenuItem.Show:
                    menu.Items.Add(Item(W.Show, "", () => radio.Hide(id, false)));
                    break;
                case DeskMenuItem.Remove:
                    menu.Items.Add(Item("Remove", "\uE74D", () => radio.Remove(id)));
                    break;
                case DeskMenuItem.Restart:
                    menu.Items.Add(Item("Restart chat", "\uE72C", () => Restart(id)));
                    break;
                case DeskMenuItem.End:
                    menu.Items.Add(Item(W.End, "", () => End(id, Agent()?.Callsign ?? radio.View?.Hidden.FirstOrDefault(a => a.Id == id)?.Callsign ?? id)));
                    break;
            }
        }
        return menu;
    }

    /// One setting: what it is now, and a submenu of its choices with the one it is on ticked. A choice that asks
    /// first is picked only once he says yes.
    MenuFlyoutSubItem Setting(string agent, DeskSetting setting)
    {
        var sub = new MenuFlyoutSubItem { Text = $"{setting.Name} · {setting.Now}" };
        foreach (var choice in setting.Choices)
        {
            var line = new ToggleMenuFlyoutItem { Text = choice.Name, IsChecked = choice.Chosen, IsEnabled = setting.Editable && !choice.Chosen };
            var c = choice;
            line.Click += async (_, _) =>
            {
                if (c.AsksFirst is { } ask)
                {
                    var dialog = new ContentDialog { Title = ask.Title, PrimaryButtonText = ask.Yes, CloseButtonText = W.Cancel, DefaultButton = ContentDialogButton.Close };
                    if (await Show(dialog) == ContentDialogResult.Primary) radio.SetSetting(agent, setting.Id, c.Id, confirmed: true);
                }
                else radio.SetSetting(agent, setting.Id, c.Id, confirmed: false);
            };
            sub.Items.Add(line);
        }
        if (setting.Note is { } note) sub.Items.Add(Note(note));
        return sub;
    }

    /// Move to: the teams on its own computer, why none other when that is so, and a new team.
    MenuFlyoutSubItem MoveTo(DeskMember? agent)
    {
        var sub = new MenuFlyoutSubItem { Text = W.MoveTo, Icon = new FontIcon { Glyph = "" } };
        if (agent != null)
        {
            foreach (var other in (radio.View?.Rooms ?? []).Where(r => agent.MoveTo.Contains(r.Id)))
            {
                var room = other.Id;
                sub.Items.Add(Item(other.Name, "", () => radio.MoveAgent(agent.Id, new DeskTeamPick.Room(room))));
            }
            if (agent.CannotMove.Length > 0) sub.Items.Add(Note(agent.CannotMove));
            sub.Items.Add(Item(W.NewTeam, "", () => MoveToNewTeam(agent)));
            // and its other computers, under the teams
            var computers = DevSamples.Computers(agent);
            if (computers.Length > 0) sub.Items.Add(new MenuFlyoutSeparator());
            foreach (var c in computers) sub.Items.Add(ComputerItem(agent, c, c.Name));
        }
        return sub;
    }

    /// The words of moving this agent to that computer, named from the one it is on.
    DeskComputerMove MoveWords(DeskMember agent, DeskComputer to)
    {
        var from = agent.Station is { } s ? radio.View?.Stations.FirstOrDefault(c => c.Id == s)?.Name : null;
        return AirbandRadioMethods.ComputerMoveWords(agent.Callsign, to.Name, from);
    }

    /// A computer it can move to, drawn as he pictures it; asked about before it goes.
    MenuFlyoutItem ComputerItem(DeskMember agent, DeskComputer to, string text) =>
        Item(text, SettingsKit.Glyph(to.Picture), () => MoveToComputer(agent, to));

    /// Asks whether its work goes with it, and moves it when he says how. Cancel is what Enter does.
    async void MoveToComputer(DeskMember agent, DeskComputer to)
    {
        var words = MoveWords(agent, to);
        var dialog = new ContentDialog { Title = words.Title, Content = Line(words.Line), PrimaryButtonText = words.WithWork, SecondaryButtonText = words.ConversationOnly, CloseButtonText = words.Cancel, DefaultButton = ContentDialogButton.Close };
        switch (await Show(dialog))
        {
            case ContentDialogResult.Primary: radio.MoveToComputer(agent.Id, to.Id, workspace: true); break;
            case ContentDialogResult.Secondary: radio.MoveToComputer(agent.Id, to.Id, workspace: false); break;
        }
    }

    // A team's menu, as the core builds it (`DeskTeamMenu`): Rename, its colour, and a new agent in it, which opens
    // the New agent card with the team's computer, tool and folder in place (TeamMenu.swift). On a team's row in
    // the list (right-click) and on the team's name at the top of its chat.

    public MenuFlyout TeamMenu(DeskRoom room) => TeamMenu(radio.Desk.TeamMenuFor(room.Id), room);

    public MenuFlyout TeamMenu(DeskTeamMenu? built, DeskRoom room)
    {
        var menu = new MenuFlyout();
        foreach (var line in built?.Items ?? [])
        {
            switch (line)
            {
                case DeskTeamMenuItem.Rename:
                    menu.Items.Add(Item(W.RenameTeam, "", () => RenameTeam(room)));
                    break;
                case DeskTeamMenuItem.Colour colour:
                    var sub = new MenuFlyoutSubItem { Text = W.Colour, Icon = new FontIcon { Glyph = "" } };
                    foreach (var choice in colour.Choices)
                    {
                        var place = choice.Place;
                        var named = AirbandRadioMethods.TeamColourName(place);
                        // each drawn in its own colour, the one the team has checked
                        var item = new RadioMenuFlyoutItem { Text = named, GroupName = "team colour", IsChecked = choice.Chosen, Icon = new FontIcon { Glyph = "", Foreground = Palette.Brush(Palette.Team(place)) } };
                        item.Click += (_, _) => radio.RecolourTeam(room.Id, place);
                        sub.Items.Add(item);
                    }
                    menu.Items.Add(sub);
                    break;
                case DeskTeamMenuItem.Org:
                    menu.Items.Add(Item(W.Org, "", () => TeamOrgDialog.Open(radio, this, room)));
                    break;
                case DeskTeamMenuItem.NewAgent:
                    menu.Items.Add(Item(W.NewAgent, "", () => NewAgentDialog.Open(radio, this, room.Id)));
                    break;
            }
        }
        return menu;
    }

    /// The "+" at the end of a team's row: a new agent in that team.
    public Button PlusFor(DeskRoom room)
    {
        var plus = new Button { Content = new FontIcon { Glyph = "", FontSize = 12 }, Padding = new Thickness(6, 4, 6, 4), Background = Palette.Clear, BorderThickness = new Thickness(0), VerticalAlignment = VerticalAlignment.Center };
        var said = AirbandRadioMethods.NewAgentIn(room.Name);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(plus, said);
        ToolTipService.SetToolTip(plus, said);
        // the New agent card, with the team's computer, its tool and its folder in place, and his defaults
        plus.Click += (_, _) => NewAgentDialog.Open(radio, this, room.Id);
        return plus;
    }

    // The questions.

    /// A box to type a name in, holding `now`: what he typed, or nothing when he cancelled.
    async Task<string?> AskName(string title, string line, string now, string yes)
    {
        var box = new TextBox { Text = now, PlaceholderText = W.Name, IsSpellCheckEnabled = false };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(box, W.Name);
        var content = new StackPanel { Spacing = 10 };
        content.Children.Add(new TextBlock { Text = line, TextWrapping = TextWrapping.Wrap, Opacity = 0.8 });
        content.Children.Add(box);
        var dialog = new ContentDialog { Title = title, Content = content, PrimaryButtonText = yes, CloseButtonText = W.Cancel, DefaultButton = ContentDialogButton.Primary };
        box.Loaded += (_, _) => { box.Focus(FocusState.Programmatic); box.SelectAll(); };
        return await Show(dialog) == ContentDialogResult.Primary ? box.Text : null;
    }

    public async void Rename(DeskMember agent)
    {
        if (await AskName(W.RenameAgent, W.RenameAgentLine, agent.Callsign, W.Rename) is { } typed) radio.RenameAgent(agent.Id, typed, agent.Callsign);
    }

    public async void RenameTeam(DeskRoom room)
    {
        if (await AskName(W.RenameTeam, W.RenameTeamLine, room.Name, W.Rename) is { } typed) radio.RenameTeam(room, typed);
    }

    async void MoveToNewTeam(DeskMember agent)
    {
        if (await AskName(W.NewTeam, AirbandRadioMethods.AgentNamed(agent.Callsign).MovesToIt, "", W.MoveYes) is { } typed) radio.MoveAgent(agent.Id, new DeskTeamPick.New(typed));
    }

    async void Restart(string id)
    {
        if (radio.Desk.RestartQuestion(id) is not { } question) return;
        var dialog = new ContentDialog { Title = question.Title, PrimaryButtonText = question.Confirm, CloseButtonText = W.Cancel, DefaultButton = ContentDialogButton.Close };
        if (question.Note is { } note) dialog.Content = Line(note);
        if (await Show(dialog) == ContentDialogResult.Primary) radio.Restart(id);
    }

    async void End(string id, string callsign)
    {
        var dialog = new ContentDialog { Title = AirbandRadioMethods.AgentNamed(callsign).EndTitle, PrimaryButtonText = W.EndYes, CloseButtonText = W.Cancel, DefaultButton = ContentDialogButton.Close };
        if (await Show(dialog) == ContentDialogResult.Primary) radio.End(id);
    }

    /// Asks before an agent he started in a terminal is taken over, and takes it over when he says so.
    public async void TakeOver(DeskMember agent)
    {
        var dialog = new ContentDialog { Title = AirbandRadioMethods.AgentNamed(agent.Callsign).TakeOverTitle, Content = Line(W.TakeOverLine), PrimaryButtonText = W.TakeOver, CloseButtonText = W.Cancel, DefaultButton = ContentDialogButton.Primary };
        if (await Show(dialog) == ContentDialogResult.Primary) radio.TakeOver(agent.Id);
    }

    /// The same before an answer that counts only once it is taken over: then it is given the answer he clicked.
    public async void TakeOverAndAnswer(DeskMember agent, ChatMessage m, Tapped tapped)
    {
        var dialog = new ContentDialog { Title = AirbandRadioMethods.AgentNamed(agent.Callsign).TakeOverTitle, Content = Line(W.TakeOverAnswerLine), PrimaryButtonText = W.TakeOverAndAnswer, CloseButtonText = W.Cancel, DefaultButton = ContentDialogButton.Primary };
        if (await Show(dialog) == ContentDialogResult.Primary) radio.TakeOverAndAnswer(m, tapped);
    }

    /// The same before a message that did not reach it: then it is sent there, once.
    public async void TakeOverAndSend(DeskMember agent, DeskOutgoing o)
    {
        var dialog = new ContentDialog { Title = AirbandRadioMethods.AgentNamed(agent.Callsign).TakeOverTitle, Content = Line(W.TakeOverSendLine), PrimaryButtonText = W.TakeOverAndSend, CloseButtonText = W.Cancel, DefaultButton = ContentDialogButton.Primary };
        if (await Show(dialog) == ContentDialogResult.Primary) radio.TakeOverAndSend(o);
    }

    /// Given back to a terminal: what carries it on there, shown for him to copy.
    void GiveBack(string agent) => radio.GiveBack(agent, async given =>
    {
        var command = new TextBlock { Text = given.Command, IsTextSelectionEnabled = true, TextWrapping = TextWrapping.Wrap, FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas") };
        var dialog = new ContentDialog { Title = W.CarryOn, Content = command, PrimaryButtonText = W.Copy, CloseButtonText = W.Done, DefaultButton = ContentDialogButton.Primary };
        if (await Show(dialog) == ContentDialogResult.Primary)
        {
            var copied = new DataPackage();
            copied.SetText(given.Command);
            Clipboard.SetContent(copied);
        }
    });

    static TextBlock Line(string text) => new() { Text = text, TextWrapping = TextWrapping.Wrap };
}
