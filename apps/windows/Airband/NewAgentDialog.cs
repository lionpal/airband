// Start a new chat, as NewAgent.swift on the Mac: the computer, then its coding tools, each a card two to a row
// with the account it uses there now, the one he picked last chosen, and the folder it works in. The
// folders his coding tools have lately had sessions in are offered first; any other folder on the computer is
// reached by walking to it, in the same dialog. Under them, the tool's settings, from its catalog row as the core
// gives them, with his defaults for new agents in place (Settings, "New agents"); what he changes here is for
// this agent only. The agent is started there with nothing to do yet. Ctrl+N, the "New agent" at the foot of the
// list, the button on an empty chat, and a team's "+" (its computer, tool and folder in place) open it.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using uniffi.airband_radio;

namespace Airband;

sealed class NewAgentDialog
{
    /// How many recent folders are offered.
    const int RecentShown = 8;
    static DeskAgentWords W => Radio.AgentWording;

    /// Where the agent is to work: a folder, and whether a new one is made inside it (called as the team is),
    /// whether a team works there already (it joins it, and its name is not his to change), and that team's name.
    sealed record Place(string Folder, string Shown, string? Called = null, bool Make = false, bool Team = false, string Name = "");

    readonly Radio radio;
    readonly AgentActions actions;
    readonly ContentDialog dialog = new() { DefaultButton = ContentDialogButton.Primary };
    readonly StackPanel page = new() { Spacing = 12, Width = 520 };
    readonly TextBox nameBox = new() { IsSpellCheckEnabled = false, PlaceholderText = W.TeamPlaceholder };

    string computer = "";
    string tool = "";
    // the coding tools a chat can start with on that computer, each with its account in use, and the one picked
    DeskChatStart[] starts = [];
    string startPicked = "";
    bool startsLoading;
    /// The start he picked last, as the core names it ([`DeskChatStart.Id`]): kept beside the app's other data.
    static string LastStartFile => Path.Combine(Radio.Folder, "new-chat-start.txt");
    static string LastStart
    {
        get { try { return File.ReadAllText(LastStartFile).Trim(); } catch (Exception) { return ""; } }
        set { try { File.WriteAllText(LastStartFile, value); } catch (Exception e) { Log.Line($"new chat: the pick was not kept: {e.GetType().Name}"); } }
    }
    DeskRecent[] recent = [];
    string projects = "";
    string projectsShown = "";
    bool loading;
    Place? place;
    bool starting;
    string? wrong;

    // the tool's settings on that computer, with his defaults chosen, and what he changed for this agent
    DeskSetting[] settings = [];
    string settingsFor = "";
    readonly Dictionary<string, string> picks = [];

    // walking to another folder
    bool walking;
    DeskFolders? here;
    readonly Dictionary<string, string> named = [];
    bool makeNew;
    bool walkLoading;
    string? walkWrong;

    NewAgentDialog(Radio radio, AgentActions actions)
    {
        this.radio = radio;
        this.actions = actions;
        dialog.Resources["ContentDialogMaxWidth"] = 640.0;
        dialog.Content = new ScrollViewer { Content = page, MaxHeight = 560, Padding = new Thickness(0, 0, 12, 0) };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(nameBox, W.Team);
        nameBox.TextChanged += (_, _) => Buttons();
        dialog.PrimaryButtonClick += (_, e) =>
        {
            // nothing closes it but Cancel, or the agent started
            e.Cancel = true;
            if (walking) Use(); else Start();
        };
        dialog.SecondaryButtonClick += (_, e) =>
        {
            e.Cancel = true;
            walking = false;
            Draw();
        };
    }

    /// Open it. Nothing is picked for him: the one computer and the one tool there are, when there is only one.
    /// For a team (`room`), the card the core makes for it: its computer, its usual tool, and its folder.
    public static async void Open(Radio radio, AgentActions actions, string? room = null)
    {
        var made = new NewAgentDialog(radio, actions);
        made.computer = radio.OnlyComputer ?? "";
        made.tool = radio.OnlyTool?.Id ?? "";
        made.Load();
        made.Draw();
        if (room != null)
            radio.Ask("Couldn’t reach your computers.", () => radio.Desk.NewAgentCard(room, null, null), (card, problem) =>
            {
                if (card == null) { made.wrong = problem; made.Draw(); return; }
                if (card.Computer is { } c && c != made.computer) { made.computer = c; made.Load(); }
                if (card.Tool is { } t) { made.tool = t; made.PickTool(t); }
                if (card.Folder is { } f) made.place = new Place(f.Path, f.Shown, Make: f.Make, Team: !f.Make, Name: f.Make ? f.Name : card.Team);
                made.nameBox.Text = f2(card);
                made.Settings();
                made.Draw();
            });
        // the computers can become known after it opens: the only one is taken, as above
        void Known()
        {
            if (made.computer.Length == 0 && radio.OnlyComputer is { } only) { made.computer = only; made.Load(); made.Draw(); }
        }
        radio.Changed += Known;
        await actions.Show(made.dialog);
        radio.Changed -= Known;
    }

    /// The agent it started, once it shows up in its team: its chat opens, as on the Mac. Given up on after a few
    /// minutes, when it never came.
    static void OpenWhenHere(Radio radio, string room, HashSet<string> before)
    {
        var until = DateTime.UtcNow.AddMinutes(3);
        void Arrived()
        {
            if (DateTime.UtcNow > until) { radio.Changed -= Arrived; return; }
            if (radio.View?.Rooms.FirstOrDefault(r => r.Id == room)?.Members.FirstOrDefault(m => !before.Contains(m.Id)) is not { } agent) return;
            radio.Changed -= Arrived;
            radio.Look(room, agent.Id);
            GridShown.On = false;
        }
        radio.Changed += Arrived;
        Arrived();
    }

    static string f2(DeskNewAgentCard card) => card.Folder is { Make: true } f ? f.Name : card.Team;

    /// What the computer will call the team: the core names it by the computer's own rule.
    string Team => AirbandRadioMethods.TeamName(place?.Team == true ? place.Name : nameBox.Text);
    bool Ready => place != null && Team.Length > 0 && !starting && (radio.OnlyComputer != null || computer.Length > 0) && (radio.OnlyTool != null || tool.Length > 0);
    bool InProjects(Place p) => p.Make && projects.Length > 0 && p.Folder == projects;
    Place NewInProjects => new(projects, projectsShown, Make: true);
    /// A folder he walked to, when it is none of the recent ones: shown with them, chosen.
    Place? Walked => place is { } p && !((recent.Any(r => r.Folder == p.Folder) && !p.Make) || InProjects(p)) ? p : null;

    void Choose(Place p, string name)
    {
        place = p;
        nameBox.Text = name;
        Draw();
    }

    void Buttons()
    {
        if (walking)
        {
            dialog.Title = W.WalkTitle;
            var words = AirbandRadioMethods.FolderWords(here?.Shown ?? "");
            dialog.PrimaryButtonText = makeNew ? words.NewFolderIn : words.UseIt;
            dialog.IsPrimaryButtonEnabled = here != null;
            dialog.SecondaryButtonText = W.Back;
        }
        else
        {
            dialog.Title = W.NewAgent;
            dialog.PrimaryButtonText = W.Start;
            dialog.IsPrimaryButtonEnabled = Ready;
            dialog.SecondaryButtonText = "";
        }
        dialog.CloseButtonText = W.Cancel;
    }

    void Draw()
    {
        Buttons();
        page.Children.Clear();
        if (walking) { DrawWalk(); return; }

        if (radio.OnlyComputer == null)
        {
            page.Children.Add(Label(W.Computer));
            page.Children.Add(Tiles((radio.View?.Stations ?? []).Select(s => Tile(new FontIcon { Glyph = AgentMarks.Glyph(s.Picture), FontSize = 24 }, s.Name, null, false, null, s.Id == computer, () =>
            {
                if (s.Id == computer) return;
                computer = s.Id;
                place = null;
                nameBox.Text = "";
                Load();
                Settings();
                Draw();
            }))));
        }
        if (starts.Length > 0 || startsLoading)
        {
            // a card per coding tool there, with the account it uses now: the chat starts as that account
            page.Children.Add(Label(W.CodingAgent));
            if (startsLoading && starts.Length == 0) page.Children.Add(new ProgressRing { IsActive = true, Width = 24, Height = 24, Margin = new Thickness(0, 14, 0, 14) });
            page.Children.Add(Tiles(starts.Select(s => Tile(AgentMarks.Tool(s.Tool, 24, Palette.Ink), s.ToolName, s.Label.Length == 0 ? "No account in use" : s.Label, s.Label.Length == 0, s.Maker, s.Id == startPicked, () => { startPicked = s.Id; tool = s.Tool; Settings(); Draw(); }))));
        }
        else if (radio.OnlyTool == null)
        {
            // a computer too old to say its tools and accounts: the tools he uses, as before
            page.Children.Add(Label(W.CodingAgent));
            page.Children.Add(Tiles(radio.UsedTools.Select(t => Tile(AgentMarks.Tool(t.Id, 24, Palette.Ink), t.Name, null, false, null, t.Id == tool, () => { tool = t.Id; Settings(); Draw(); }))));
        }

        page.Children.Add(Label(W.RecentFolders));
        var folders = new StackPanel { Spacing = 8 };
        if (loading && recent.Length == 0) folders.Children.Add(new ProgressRing { IsActive = true, Width = 24, Height = 24, Margin = new Thickness(0, 14, 0, 14) });
        if (projects.Length > 0)
            folders.Children.Add(Row(AirbandRadioMethods.FolderWords(projectsShown).NewFolderIn, "", "", place is { } p && InProjects(p), () => Choose(NewInProjects, "")));
        foreach (var r in recent.Take(RecentShown))
        {
            var chosen = place?.Folder == r.Folder && place?.Make == false;
            folders.Children.Add(Row(r.Name.Length == 0 ? r.Shown : r.Name, r.Shown, Meta(r), chosen, () => Choose(new Place(r.Folder, r.Shown, Team: r.Team, Name: r.Name), r.Name)));
        }
        if (Walked is { } walked)
            folders.Children.Add(Row(walked.Make ? W.NewFolder : walked.Called ?? walked.Shown, walked.Make ? AirbandRadioMethods.FolderWords(walked.Shown).Inside : walked.Shown, "", true, () => { }));
        if (!loading && recent.Length == 0 && Walked == null && projects.Length == 0)
            folders.Children.Add(new TextBlock { Text = computer.Length == 0 ? W.PickComputer : W.NoFoldersYet, Foreground = Palette.Brush(Palette.Quiet), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 4, 0, 4) });
        var another = new Button { HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch, MinHeight = 48, IsEnabled = computer.Length > 0, Padding = new Thickness(14, 8, 14, 8) };
        var anotherRow = new Grid();
        anotherRow.Children.Add(new TextBlock { Text = W.ChooseFolder, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center });
        anotherRow.Children.Add(new FontIcon { Glyph = "", FontSize = 12, HorizontalAlignment = HorizontalAlignment.Right, Foreground = Palette.Brush(Palette.Dim) });
        another.Content = anotherRow;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(another, W.ChooseFolder);
        another.Click += (_, _) =>
        {
            walking = true;
            if (here == null) Open("");
            Draw();
        };
        folders.Children.Add(another);
        page.Children.Add(folders);

        if (place != null)
        {
            page.Children.Add(Label(W.Team));
            if (place.Team)
                page.Children.Add(new Border { Background = Palette.Brush(Palette.Field), CornerRadius = new CornerRadius(8), Padding = new Thickness(12, 10, 12, 10), Child = new TextBlock { Text = place.Name, Foreground = Palette.Brush(Palette.Soft) } });
            else
                page.Children.Add(nameBox);
        }
        DrawSettings();
        if (starting) page.Children.Add(new ProgressBar { IsIndeterminate = true });
        if (wrong != null) page.Children.Add(Wrong(wrong));
    }

    /// The tool's settings, each a box whose first item is the tool's own default; his default for new agents is
    /// chosen, and what he picks is for this agent only.
    void DrawSettings()
    {
        if (settings.Length == 0) return;
        page.Children.Add(Label(AirbandRadioMethods.NewAgentWords().Settings));
        var grid = new Grid { ColumnSpacing = 12, RowSpacing = 8 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var row = 0;
        foreach (var s in settings)
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            var name = new TextBlock { Text = s.Name, VerticalAlignment = VerticalAlignment.Center };
            Grid.SetRow(name, row);
            grid.Children.Add(name);
            var box = Picker(s);
            Grid.SetRow(box, row);
            Grid.SetColumn(box, 1);
            grid.Children.Add(box);
            row++;
        }
        page.Children.Add(grid);
    }

    ComboBox Picker(DeskSetting s)
    {
        var box = new ComboBox { MinWidth = 220 };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(box, s.Name);
        var chosen = s.Choices.FirstOrDefault(c => c.Chosen)?.Id ?? "";
        // the tool's own default: what "now" says when none of his is chosen
        box.Items.Add(new ComboBoxItem { Content = chosen.Length == 0 ? s.Now : AirbandRadioMethods.NewAgentWords().Unset, Tag = "" });
        foreach (var c in s.Choices) box.Items.Add(new ComboBoxItem { Content = c.Name, Tag = c.Id });
        var now = picks.TryGetValue(s.Id, out var p) ? p : chosen;
        box.SelectedItem = box.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == now);
        box.SelectionChanged += async (_, _) =>
        {
            if (box.SelectedItem is not ComboBoxItem { Tag: string id } || id == now) return;
            if (s.Choices.FirstOrDefault(c => c.Id == id)?.AsksFirst is { } ask)
            {
                // asked over this dialog: the dialog is put away, and shown again after
                dialog.Hide();
                var q = new ContentDialog { Title = ask.Title, PrimaryButtonText = ask.Yes, CloseButtonText = W.Cancel, DefaultButton = ContentDialogButton.Close };
                var yes = await actions.Show(q) == ContentDialogResult.Primary;
                if (yes) { picks[s.Id] = id; confirmed = true; }
                Draw();
                await actions.Show(dialog);
                return;
            }
            picks[s.Id] = id;
            now = id;
        };
        return box;
    }

    /// He said yes to a choice that lets this agent do everything.
    bool confirmed;

    /// Ask the computer for the tool's settings, with his defaults chosen, when the computer or tool changed.
    void Settings()
    {
        var t = tool.Length > 0 ? tool : radio.OnlyTool?.Id ?? "";
        var key = computer + "/" + t;
        if (t.Length == 0 || computer.Length == 0 || key == settingsFor) return;
        settingsFor = key;
        picks.Clear();
        confirmed = false;
        settings = [];
        var on = computer;
        radio.Ask("Couldn’t read its settings.", () => radio.Desk.AgentDefaults(on, t), (found, _) =>
        {
            if (settingsFor != key) return;
            settings = found ?? [];
            if (!walking) Draw();
        });
    }

    void DrawWalk()
    {
        page.Children.Add(new TextBlock { Text = here?.Shown ?? " ", Foreground = Palette.Brush(Palette.Soft), TextWrapping = TextWrapping.Wrap });
        var list = new StackPanel { Background = Palette.Brush(Palette.Card), CornerRadius = new CornerRadius(10) };
        if (here != null)
        {
            if (here.Up is { } up) list.Children.Add(Line("", W.Up, true, () => Open(up)));
            foreach (var folder in here.Folders)
            {
                var path = folder.Path;
                list.Children.Add(Line("", folder.Name, false, () => Open(path)));
            }
            if (here.Folders.Length == 0) list.Children.Add(new TextBlock { Text = W.NoFoldersInside, Foreground = Palette.Brush(Palette.Quiet), Margin = new Thickness(14, 14, 14, 14) });
        }
        else if (walkLoading) list.Children.Add(new ProgressRing { IsActive = true, Width = 24, Height = 24, Margin = new Thickness(0, 30, 0, 30) });
        page.Children.Add(list);
        var make = new ToggleSwitch { Header = null, OnContent = W.MakeFolder, OffContent = W.MakeFolder, IsOn = makeNew };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(make, W.MakeFolder);
        make.Toggled += (_, _) => { makeNew = make.IsOn; Buttons(); };
        page.Children.Add(make);
        if (walkWrong != null) page.Children.Add(Wrong(walkWrong));
    }

    static TextBlock Label(string text) => new() { Text = text, FontSize = 13, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet), Margin = new Thickness(0, 4, 0, 0) };
    static TextBlock Wrong(string text) => new() { Text = text, Foreground = new Microsoft.UI.Xaml.Media.SolidColorBrush(Microsoft.UI.Colors.IndianRed), TextWrapping = TextWrapping.Wrap };

    /// Choices as cards two to a row, as on the iPhone (NewAgent.swift `PickTile`): a click picks one at once.
    static FrameworkElement Tiles(IEnumerable<FrameworkElement> all)
    {
        var grid = new Grid { ColumnSpacing = 10, RowSpacing = 10 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var n = 0;
        foreach (var tile in all)
        {
            if (n % 2 == 0) grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            Grid.SetRow(tile, n / 2);
            Grid.SetColumn(tile, n % 2);
            grid.Children.Add(tile);
            n++;
        }
        return grid;
    }

    /// One card to pick: its mark on top, then its name, a line under it (quiet when it says nothing is there), and
    /// who makes it. The chosen one is ringed.
    static FrameworkElement Tile(FrameworkElement mark, string name, string? detail, bool dimDetail, string? maker, bool chosen, Action tap)
    {
        var words = new StackPanel { Spacing = 3 };
        mark.HorizontalAlignment = HorizontalAlignment.Left;
        mark.Margin = new Thickness(0, 0, 0, 4);
        words.Children.Add(mark);
        words.Children.Add(new TextBlock { Text = name, FontWeight = FontWeights.SemiBold, TextWrapping = TextWrapping.Wrap, MaxLines = 2, TextTrimming = TextTrimming.CharacterEllipsis });
        if (detail is { Length: > 0 }) words.Children.Add(new TextBlock { Text = detail, FontSize = 12, Foreground = Palette.Brush(dimDetail ? Palette.Quiet : Palette.Soft), TextTrimming = TextTrimming.CharacterEllipsis });
        if (maker is { Length: > 0 }) words.Children.Add(new TextBlock { Text = maker, FontSize = 11, Foreground = Palette.Brush(Palette.Quiet), TextTrimming = TextTrimming.CharacterEllipsis });
        var button = new Button
        {
            Content = words,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Left,
            VerticalContentAlignment = VerticalAlignment.Top,
            Padding = new Thickness(12),
            MinHeight = 72,
            CornerRadius = new CornerRadius(14),
            BorderBrush = chosen ? Palette.Brush(Palette.Signal) : Palette.Clear,
            BorderThickness = new Thickness(chosen ? 2 : 0),
        };
        var called = string.Join(", ", new[] { name, detail, maker }.Where(w => !string.IsNullOrEmpty(w)));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, called);
        if (chosen) Microsoft.UI.Xaml.Automation.AutomationProperties.SetItemStatus(button, "chosen");
        button.Click += (_, _) => tap();
        return button;
    }

    /// Pick the start of this tool, when the computer has one: a team's usual tool, as its card says.
    void PickTool(string t)
    {
        if ((starts.FirstOrDefault(s => s.Tool == t && s.Live) ?? starts.FirstOrDefault(s => s.Tool == t)) is { } found) startPicked = found.Id;
    }

    /// Ask the computer for its coding tools and the account each uses now. The one he picked last is chosen, else
    /// a tool already chosen, else the first with an account in use, else the first.
    void LoadStarts()
    {
        if (computer.Length == 0) { (starts, startPicked, startsLoading) = ([], "", false); return; }
        startsLoading = true;
        var asked = computer;
        radio.Ask("Couldn’t read its coding tools. Try again.", () => radio.Desk.ChatStarts(asked), (found, _) =>
        {
            if (asked != computer) return;
            startsLoading = false;
            starts = found ?? [];
            var last = LastStart;
            var first = starts.FirstOrDefault(s => s.Id == last) ?? (tool.Length > 0 ? starts.FirstOrDefault(s => s.Tool == tool) : null) ?? starts.FirstOrDefault(s => s.Live) ?? starts.FirstOrDefault();
            if (first != null) { startPicked = first.Id; tool = first.Tool; Settings(); }
            if (!walking) Draw();
        });
    }

    /// One folder to pick: its name, where it is, and which tools worked there and when.
    static FrameworkElement Row(string title, string path, string meta, bool chosen, Action tap)
    {
        var grid = new Grid { ColumnSpacing = 12 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.Children.Add(new FontIcon { Glyph = "", FontSize = 18, Foreground = Palette.Brush(chosen ? Palette.Ink : Palette.Quiet), VerticalAlignment = VerticalAlignment.Center });
        var words = new StackPanel { Spacing = 2 };
        words.Children.Add(new TextBlock { Text = title, FontWeight = FontWeights.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis });
        if (path.Length > 0) words.Children.Add(new TextBlock { Text = path, FontSize = 12, Foreground = Palette.Brush(Palette.Quiet), TextTrimming = TextTrimming.CharacterEllipsis });
        Grid.SetColumn(words, 1);
        grid.Children.Add(words);
        if (meta.Length > 0)
        {
            var m = new TextBlock { Text = meta, FontSize = 12, Foreground = Palette.Brush(Palette.Quiet), TextAlignment = TextAlignment.Right, VerticalAlignment = VerticalAlignment.Center };
            Grid.SetColumn(m, 2);
            grid.Children.Add(m);
        }
        var button = new Button
        {
            Content = grid,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Padding = new Thickness(14, 9, 14, 9),
            MinHeight = 52,
            BorderBrush = chosen ? Palette.Brush(Palette.Ink) : Palette.Clear,
            BorderThickness = new Thickness(chosen ? 2 : 1),
        };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, path.Length > 0 && path != title ? $"{title}, {path}" : title);
        if (chosen) Microsoft.UI.Xaml.Automation.AutomationProperties.SetItemStatus(button, "chosen");
        button.Click += (_, _) => tap();
        return button;
    }

    /// One line of the walk: a folder to go into, or the way up.
    static FrameworkElement Line(string glyph, string text, bool dim, Action tap)
    {
        var grid = new Grid { ColumnSpacing = 12 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.Children.Add(new FontIcon { Glyph = glyph, FontSize = 16, Foreground = Palette.Brush(dim ? Palette.Soft : Palette.Quiet) });
        var words = new TextBlock { Text = text, Foreground = Palette.Brush(dim ? Palette.Soft : Palette.Ink), TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center };
        Grid.SetColumn(words, 1);
        grid.Children.Add(words);
        if (!dim)
        {
            var chevron = new FontIcon { Glyph = "", FontSize = 12, Foreground = Palette.Brush(Palette.Dim) };
            Grid.SetColumn(chevron, 2);
            grid.Children.Add(chevron);
        }
        var button = new Button { Content = grid, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch, Padding = new Thickness(14, 10, 14, 10), Background = Palette.Clear, BorderThickness = new Thickness(0), MinHeight = 44 };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, text);
        button.Click += (_, _) => tap();
        return button;
    }

    /// Which coding tools worked there, and how long ago.
    static string Meta(DeskRecent r)
    {
        var lines = new List<string>();
        if (r.Tools.Length > 0) lines.Add(string.Join(", ", r.Tools));
        if (r.At > 0) lines.Add(AirbandRadioMethods.AgoWords(r.At));
        return string.Join("\n", lines);
    }

    void Load()
    {
        LoadStarts();
        // with no computer picked there is nowhere to list folders from yet
        if (computer.Length == 0) { (recent, projects, projectsShown, loading, wrong) = ([], "", "", false, null); return; }
        (loading, wrong) = (true, null);
        var asked = computer;
        radio.RecentFolders(computer, (found, problem) =>
        {
            if (asked != computer) return;
            loading = false;
            if (found != null)
            {
                (recent, projects, projectsShown) = (found.Folders, found.Projects, found.ProjectsShown);
                // nowhere he has worked yet: a new folder in the projects folder is chosen for him, and he names it
                if (found.Folders.Length == 0 && found.Projects.Length > 0 && place == null) { place = NewInProjects; nameBox.Text = ""; }
            }
            else (recent, projects, projectsShown, wrong) = ([], "", "", problem);
            Draw();
        });
    }

    /// Go into a folder on the walk: "" is his home folder.
    void Open(string path)
    {
        (walkLoading, walkWrong) = (true, null);
        radio.Folders(computer, path, (found, problem) =>
        {
            walkLoading = false;
            if (found != null)
            {
                here = found;
                foreach (var f in found.Folders) named[f.Path] = f.Name;
            }
            else walkWrong = problem;
            if (walking) Draw();
        });
    }

    /// The folder he walked to is the one: a folder that is there gives the team its name; a new one he names.
    void Use()
    {
        if (here == null) return;
        named.TryGetValue(here.Path, out var called);
        var chosen = new Place(here.Path, here.Shown, called, makeNew, here.HasTeam && !makeNew, makeNew ? "" : here.Team);
        walking = false;
        Choose(chosen, chosen.Name);
    }

    void Start()
    {
        if (place is not { } p || !Ready) return;
        (starting, wrong) = (true, null);
        Draw();
        // the team's name as the core cleans it: also what a new folder is called
        // only what he changed for this agent: a setting left out is started with his default
        var chosen = new Dictionary<string, string>(picks);
        var before = (radio.View?.Rooms ?? []).SelectMany(r => r.Members).Select(m => m.Id).ToHashSet();
        // as the account the tool he picked uses there, or the one he picked
        var start = starts.FirstOrDefault(s => s.Id == startPicked && s.Tool == tool);
        // the new agent opens as soon as it is listed, on that computer, even before the computer answers the start
        var on = computer;
        var opened = false;
        void Listed()
        {
            if (opened) return;
            var agent = (radio.View?.Rooms ?? []).SelectMany(r => r.Members.Select(m => (room: r.Id, m))).FirstOrDefault(x => !before.Contains(x.m.Id) && (on.Length == 0 || x.m.Station == on));
            if (agent.m == null) return;
            opened = true;
            radio.Changed -= Listed;
            if (start != null) LastStart = start.Id;
            GridShown.On = false;
            dialog.Hide();
            radio.Look(agent.room, agent.m.Id);
        }
        radio.Changed += Listed;
        // read here, on the window's thread: the name box cannot be read from the thread the core is called on
        var team = Team;
        radio.Ask("The chat did not start.", () => radio.Desk.NewTeamAs(computer.Length == 0 ? null : computer, team, p.Folder, p.Make, tool.Length == 0 ? null : tool, start?.Account, chosen), (string? made, string? problem) =>
        {
            starting = false;
            if (opened) return;
            if (made != null)
            {
                radio.Changed -= Listed;
                if (start != null) LastStart = start.Id;
                radio.OpenMade();
                GridShown.On = false;
                dialog.Hide();
                OpenWhenHere(radio, made, before);
            }
            else
            {
                radio.Changed -= Listed;
                wrong = problem;
                Draw();
            }
        });
    }
}
