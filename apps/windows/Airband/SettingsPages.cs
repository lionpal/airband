// The pages Settings opens that are more than a picker: how his summaries are written (SummaryBrief.swift), the
// accounts his agents run under (AccountsView.swift), and how each computer is reached (ConnectionPage.swift).
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.Foundation;

namespace Airband;

/// How the model that writes his summaries is told to write them: the whole text, his to change. The core keeps
/// it and sends it to his computers.
sealed partial class BriefPage : StackPanel
{
    readonly Radio radio;
    readonly TextBox text = new() { AcceptsReturn = true, TextWrapping = TextWrapping.Wrap, MinHeight = 320, FontSize = 15 };
    readonly Button save = new() { Content = Radio.Said.Save, Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
    readonly TextBlock wrong = SettingsKit.Wrong("");
    string kept = "";
    bool loaded;

    public BriefPage(Radio radio)
    {
        this.radio = radio;
        Spacing = 10;
        AutomationProperties.SetName(text, Radio.Said.SummaryBrief);
        text.TextChanged += (_, _) => save.IsEnabled = Typed != kept;
        save.Click += (_, _) => Save();
        var reset = new Button { Content = Radio.Said.Reset };
        reset.Click += async (_, _) =>
        {
            var dialog = new ContentDialog { XamlRoot = XamlRoot, Title = Radio.Said.ResetQuestion, PrimaryButtonText = Radio.Said.Reset, CloseButtonText = Radio.Said.Cancel, DefaultButton = ContentDialogButton.Close };
                if (await SettingsKit.Ask(dialog) != ContentDialogResult.Primary) return;
            radio.Desk.ResetSummaryBrief();
            Load();
        };
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        buttons.Children.Add(save);
        buttons.Children.Add(reset);
        // the buttons over the text, as a toolbar is: the text runs as long as he writes it
        Children.Add(buttons);
        Children.Add(wrong);
        Children.Add(text);
    }

    /// What he wrote, its lines ended as the core ends them: a text box ends each with a return alone.
    string Typed => text.Text.Replace("\r\n", "\n").Replace('\r', '\n');

    public void Draw()
    {
        // what the core said when the page opened: his typing is not replaced while he is on it
        if (!loaded && radio.Settings != null) Load();
    }

    void Load()
    {
        radio.Refresh();
        if (radio.Settings?.Brief is not { } brief) return;
        loaded = true;
        (text.Text, kept) = (brief, brief);
        Wrong(null);
        save.IsEnabled = false;
    }

    void Save()
    {
        try
        {
            radio.Desk.SetSummaryBrief(Typed);
            Load();
        }
        catch (RadioException e) { Wrong(AirbandRadioMethods.ErrorWords(e)); }
        catch (uniffi.airband_radio.UniffiException) { Wrong(Radio.Said.NotSaved); }
    }

    void Wrong(string? why)
    {
        wrong.Text = why ?? "";
        wrong.Visibility = why == null ? Visibility.Collapsed : Visibility.Visible;
    }
}

/// The accounts his agents run under, by computer and in it by coding tool: how much of each is used, and a click
/// to move every session on that computer to another one. Signing in to a new account is done at the computer.
sealed partial class AccountsPage : StackPanel
{
    readonly Radio radio;
    string shape = "";
    bool copied;

    public AccountsPage(Radio radio)
    {
        this.radio = radio;
        Spacing = 14;
    }

    /// With several computers, the one whose accounts are shown, by id: nothing while the computers are listed.
    public string? Station { get; private set; }
    /// That computer's name, for the way back to the list.
    public string? StationName => Station is { } id ? radio.Accounts.FirstOrDefault(a => a.Station == id)?.Name ?? id : null;

    /// One computer's accounts, or (nothing) the list of computers again.
    public void Show(string? station)
    {
        Station = station;
        shape = "";
        Draw();
    }

    public void Draw()
    {
        var now = string.Join("|", radio.Accounts.Select(a => $"{a}{string.Join(",", a.Accounts.Select(x => $"{x}{string.Join(";", x.Limits)}"))}")) + $"|{radio.AccountsLoading}|{string.Join(",", radio.AccountsProblems.Select(p => p.Key + p.Value))}|{radio.Switching}|{copied}|{Station}";
        if (now == shape) return;
        shape = now;
        Children.Clear();

        var top = new Grid();
        if (radio.AccountsLoading) top.Children.Add(new ProgressRing { IsActive = true, Width = 20, Height = 20, HorizontalAlignment = HorizontalAlignment.Right });
        else
        {
            var again = new Button { Content = new FontIcon { Glyph = "\uE72C", FontSize = 14 }, HorizontalAlignment = HorizontalAlignment.Right };
            AutomationProperties.SetName(again, Radio.Said.CheckAgain);
            ToolTipService.SetToolTip(again, Radio.Said.CheckAgain);
            again.Click += (_, _) => radio.LoadAccounts(true);
            top.Children.Add(again);
        }
        Children.Add(top);

        // what went wrong on the computer shown, or on each when they are listed
        foreach (var (at, problem) in radio.AccountsProblems)
            if (Station == null || Station == at) Children.Add(SettingsKit.Wrong(Station == null && radio.Accounts.FirstOrDefault(a => a.Station == at)?.Name is { } name ? $"{name}: {problem}" : problem));
        if (radio.Accounts.Length == 0 && radio.AccountsLoading) { Children.Add(SettingsKit.Note(Radio.Said.Checking, 15)); return; }
        // by computer, then tool, then account (the one in use first); with several computers each opens its own
        var computers = AirbandRadioMethods.AccountsShown(radio.Accounts);
        var one = computers.FirstOrDefault(c => c.Station == Station);
        if (computers.Length > 1 && one == null)
        {
            foreach (var c in computers)
            {
                var picture = radio.Computers.FirstOrDefault(x => x.Id == c.Station)?.Picture;
                var station = c.Station;
                Children.Add(SettingsKit.Link(c.Name, "", () => { Show(station); Opened?.Invoke(); }, picture is { } p ? SettingsKit.Glyph(p) : ""));
            }
            return;
        }
        var computer = computers.Length > 1 ? one : computers.FirstOrDefault();
        if (computer == null) { Children.Add(AddAccount()); return; }
        foreach (var tool in computer.Tools)
        {
            // each tool under its name, its accounts in it
            Children.Add(new TextBlock { Text = tool.Name, FontSize = 20, FontWeight = FontWeights.SemiBold, Margin = new Thickness(0, 8, 0, 0) });
            foreach (var r in tool.Rows) Children.Add(Row(r, computer.Name, tool.Name));
        }
        if (computer.Note is { } note) Children.Add(SettingsKit.Note(note, 14));
        Children.Add(AddAccount());
    }

    /// He opened one computer's accounts: the breadcrumb goes one deeper.
    public event Action? Opened;

    FrameworkElement Row(AccountRow r, string computer, string tool)
    {
        var a = r.Entry;
        var column = new StackPanel { Spacing = 10 };
        var head = new Grid();
        var names = new StackPanel { Spacing = 2 };
        names.Children.Add(new TextBlock { Text = r.Shown, FontSize = 16, FontWeight = FontWeights.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis });
        if (r.ComputerName.Length > 0) names.Children.Add(SettingsKit.Note(r.ComputerName));
        head.Children.Add(names);
        if (radio.Switching == (r.Station, a.Id)) head.Children.Add(new ProgressRing { IsActive = true, Width = 18, Height = 18, HorizontalAlignment = HorizontalAlignment.Right });
        else if (a.Live) head.Children.Add(new TextBlock { Text = Radio.Said.InUse, FontSize = 13, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Signal), HorizontalAlignment = HorizontalAlignment.Right });
        column.Children.Add(head);
        if (a.Problem is { } problem) column.Children.Add(new TextBlock { Text = problem, FontSize = 14, Foreground = Palette.Brush(Palette.Ask), TextWrapping = TextWrapping.Wrap });
        foreach (var limit in a.Limits)
        {
            var level = AirbandRadioMethods.LimitLevel(limit.Used);
            var colour = level switch { LimitLevel.NearlyAll => SettingsKit.Red, LimitLevel.Most => Palette.Brush(Palette.Ask), _ => Palette.Brush(Palette.Signal) };
            column.Children.Add(new ProgressBar { Value = Math.Clamp(limit.Used, 0, 1) * 100, Maximum = 100, Foreground = colour, Height = 6, MinHeight = 6, CornerRadius = new CornerRadius(3) });
            var line = $"{limit.Name} {Math.Round(limit.Used * 100)}%";
            if (limit.ResetsAt is { } at) line += $" · {Radio.Said.Resets} {DateTimeOffset.FromUnixTimeMilliseconds((long)at).LocalDateTime:ddd h:mm tt}";
            column.Children.Add(SettingsKit.Note(line));
        }
        var card = new Button
        {
            Content = column,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Padding = new Thickness(16),
            CornerRadius = new CornerRadius(12),
            Background = SettingsKit.Card,
            BorderThickness = new Thickness(1),
            BorderBrush = a.Live ? Palette.Brush(Palette.Signal, 0.45) : SettingsKit.Stroke,
        };
        AutomationProperties.SetName(card, a.Live ? $"{r.Shown}, {Radio.Said.InUse}" : $"{Radio.Said.SwitchTo} {r.Shown}");
        // not disabled: that would fade the one in use
        card.Click += async (_, _) => { if (!a.Live && radio.Switching == null && await Asked(r, computer, tool)) radio.UseAccount(r.Station, a); };
        return card;
    }

    /// A switch moves every session on that computer at once: asked first, in the core's words, and warned when the
    /// account has an allowance used up (then Switch is drawn as one that does harm).
    async Task<bool> Asked(AccountRow r, string computer, string tool)
    {
        var ask = AirbandRadioMethods.AccountSwitch(computer, tool, r);
        var dialog = new ContentDialog { XamlRoot = XamlRoot, Title = ask.Question, PrimaryButtonText = ask.Switch, CloseButtonText = ask.Cancel, DefaultButton = ask.UsedUp == null ? ContentDialogButton.Primary : ContentDialogButton.Close };
        if (ask.UsedUp is { } limit)
        {
            var until = limit.ResetsAt is { } at ? $"{DateTimeOffset.FromUnixTimeMilliseconds((long)at).LocalDateTime:ddd h:mm tt}" : null;
            dialog.Content = new TextBlock { Text = AirbandRadioMethods.AccountUsedUp(limit, until), TextWrapping = TextWrapping.Wrap };
            dialog.PrimaryButtonStyle = Danger();
        }
        return await SettingsKit.Ask(dialog) == ContentDialogResult.Primary;
    }

    /// A button drawn as one that does harm: red.
    static Style Danger()
    {
        var style = new Style(typeof(Button)) { BasedOn = (Style)Application.Current.Resources["AccentButtonStyle"] };
        style.Setters.Add(new Setter(Control.BackgroundProperty, SettingsKit.Red));
        return style;
    }

    /// How he adds an account: the command to run on his computer, which he can copy.
    FrameworkElement AddAccount()
    {
        var column = new StackPanel { Spacing = 8 };
        column.Children.Add(SettingsKit.Note(Radio.Said.AddAccount, 14));
        var row = new Grid();
        row.Children.Add(new TextBlock { Text = Radio.Said.AddAccountCommand, FontFamily = new FontFamily("Cascadia Mono, Consolas"), FontSize = 15, VerticalAlignment = VerticalAlignment.Center });
        row.Children.Add(new FontIcon { Glyph = copied ? "\uE73E" : "\uE8C8", FontSize = 14, HorizontalAlignment = HorizontalAlignment.Right });
        var copy = new Button { Content = row, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch, Padding = new Thickness(14, 12, 14, 12), CornerRadius = new CornerRadius(10) };
        AutomationProperties.SetName(copy, copied ? Radio.Said.Copied : $"{Radio.Said.Copy} {Radio.Said.AddAccountCommand}");
        copy.Click += (_, _) =>
        {
            SettingsKit.Copy(Radio.Said.AddAccountCommand);
            // copied here to paste on the computer: the paste offer does not offer it back
            radio.Desk.PutPasteAside(SettingsKit.ClipboardChange());
            copied = true;
            Draw();
        };
        column.Children.Add(copy);
        return column;
    }
}

/// How each computer can be reached, drawn: this computer, the relay and his computer, with a line for each way
/// between them, green when it works, red and crossed when it failed, grey and dashed when it was not tried or
/// this pairing has no relay. And the record to copy when something is wrong. All of it is what this app saw
/// itself and kept; nothing here is sent anywhere.
sealed partial class ConnectionPage : StackPanel
{
    readonly Radio radio;
    readonly Button copy = new();
    readonly StackPanel computers = new() { Spacing = 12 };
    readonly List<WaysDiagram> diagrams = [];
    string shape = "";
    bool open = true;

    public ConnectionPage(Radio radio)
    {
        this.radio = radio;
        Spacing = 12;
        copy.Content = Radio.Said.CopyRecord;
        copy.Click += (_, _) =>
        {
            SettingsKit.Copy(radio.Diagnostics());
            copy.Content = Radio.Said.Copied;
        };
        Children.Add(computers);
        Children.Add(SettingsKit.Row(Radio.Said.CopyRecord, Radio.Said.RecordNote, copy, "\uE9D9"));
    }

    /// The page is up: the core says how each computer was reached while it is.
    public void Opened()
    {
        radio.Desk.ConnectionOpen(true);
        radio.Refresh();
    }

    /// He left the page: the core stops saying how each computer was reached.
    public void Close()
    {
        if (!open) return;
        open = false;
        foreach (var d in diagrams) d.Stop();
        radio.Desk.ConnectionOpen(false);
        radio.Refresh();
    }

    /// How each computer can be reached, as the core says while this page is open; made-up ones in development,
    /// to see every state (AIRBAND_DEV_REACH=all).
    DeskReach[] Reach => Environment.GetEnvironmentVariable("AIRBAND_DEV_REACH") is { Length: > 0 } dev ? DevReach(dev) : radio.View?.Reach ?? [];

    public void Draw()
    {
        var reach = Reach;
        var now = string.Join("|", reach.Select(r => $"{r}{radio.PictureOf(r.Id)}"));
        if (now == shape) return;
        shape = now;
        foreach (var d in diagrams) d.Stop();
        diagrams.Clear();
        computers.Children.Clear();
        foreach (var r in reach)
        {
            var column = new StackPanel { Spacing = 8 };
            var head = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            head.Children.Add(new FontIcon { Glyph = SettingsKit.Glyph(radio.PictureOf(r.Id)), FontSize = 14 });
            head.Children.Add(new TextBlock { Text = r.ComputerName, FontWeight = FontWeights.SemiBold });
            column.Children.Add(head);
            var diagram = new WaysDiagram(r, SettingsKit.Glyph(radio.PictureOf(r.Id)));
            diagrams.Add(diagram);
            column.Children.Add(diagram);
            foreach (var path in new[] { r.Relay, r.Near })
                if (path is DeskPath.Failed failed) column.Children.Add(SettingsKit.Note(failed.Why));
            computers.Children.Add(SettingsKit.Box(column, 16));
        }
    }

    static DeskReach[] DevReach(string which)
    {
        var all = new (string, DeskReach)[]
        {
            ("working", new DeskReach("dev-working", "Studio", new DeskPath.Working(), new DeskPath.Working(), DeskWay.Near)),
            ("nearFailed", new DeskReach("dev-near-failed", "Laptop", new DeskPath.Working(), new DeskPath.Failed("Your computer did not answer in time."), DeskWay.Relay)),
            ("noRelay", new DeskReach("dev-no-relay", "Mini", new DeskPath.Off(), new DeskPath.Working(), DeskWay.Near)),
        };
        return all.Where(x => which == "all" || x.Item1 == which).Select(x => x.Item2).ToArray();
    }
}

/// One computer's two ways, drawn: this computer on the left, his computer on the right with the straight way
/// between them, and the relay above, with the way through it. A way in use, or being tried, moves.
sealed partial class WaysDiagram : Grid
{
    static readonly Windows.UI.Color FailedRed = Windows.UI.Color.FromArgb(255, 245, 97, 92);
    readonly DeskReach reach;
    readonly string computer;
    readonly Canvas canvas = new();
    readonly List<Shape> moving = [];
    readonly DispatcherTimer timer = new() { Interval = TimeSpan.FromMilliseconds(40) };

    public WaysDiagram(DeskReach reach, string computer)
    {
        this.reach = reach;
        this.computer = computer;
        Height = 134;
        Children.Add(canvas);
        SizeChanged += (_, _) => Lay();
        timer.Tick += (_, _) => { foreach (var s in moving) s.StrokeDashOffset -= 0.4; };
        AutomationProperties.SetName(this, $"{AirbandRadioMethods.WayWords(DeskWay.Relay, reach.Relay, reach.Now == DeskWay.Relay)}. {AirbandRadioMethods.WayWords(DeskWay.Near, reach.Near, reach.Now == DeskWay.Near)}");
    }

    public void Stop() => timer.Stop();

    void Lay()
    {
        canvas.Children.Clear();
        moving.Clear();
        var w = ActualWidth;
        if (w < 160) return;
        Point here = new(26, 104), there = new(w - 26, 104), relay = new(w / 2, 26);
        Way([new(here.X, here.Y - 26), new(here.X, relay.Y), new(relay.X - 26, relay.Y)], [new(relay.X + 26, relay.Y), new(there.X, relay.Y), new(there.X, there.Y - 26)], reach.Relay, reach.Now == DeskWay.Relay);
        Way([new(here.X + 30, here.Y), new(there.X - 30, there.Y)], null, reach.Near, reach.Now == DeskWay.Near);
        Node("\uE839", here, true, Radio.Said.ThisDevice);
        Node("\uE753", relay, reach.Relay is not DeskPath.Off, Radio.Said.Relay);
        Node(computer, there, true, reach.ComputerName);
        if (moving.Count > 0) timer.Start(); else timer.Stop();
    }

    void Way(Point[] points, Point[]? second, DeskPath path, bool inUse)
    {
        var colour = path switch { DeskPath.Working => Palette.Signal, DeskPath.Failed => FailedRed, _ => Palette.Dim };
        // grey ways are dashed: not tried, being tried, or not there
        var dashed = path is not (DeskPath.Working or DeskPath.Failed);
        var moves = path is DeskPath.Trying || inUse;
        foreach (var part in second == null ? [points] : new[] { points, second })
        {
            var line = new Polyline { Stroke = Palette.Brush(colour, path is DeskPath.Working && !inUse ? 0.55 : 1), StrokeThickness = inUse ? 3 : 2, StrokeLineJoin = PenLineJoin.Round, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round };
            foreach (var p in part) line.Points.Add(p);
            if (dashed) line.StrokeDashArray = [2.5, 3];
            canvas.Children.Add(line);
            if (dashed && moves) moving.Add(line);
            // what is in use: a brighter run along it, going towards the computer
            if (inUse && path is DeskPath.Working)
            {
                var run = new Polyline { Stroke = Palette.Brush(Microsoft.UI.Colors.White, 0.55), StrokeThickness = 1.5, StrokeDashArray = [1.3, 9.3], StrokeDashCap = PenLineCap.Round };
                foreach (var p in part) run.Points.Add(p);
                canvas.Children.Add(run);
                moving.Add(run);
            }
        }
        if (path is DeskPath.Failed)
        {
            // crossed out halfway along its last run before the relay, or along the whole of it
            var (a, b) = (points[^2], points[^1]);
            var cross = new Border { Width = 20, Height = 20, CornerRadius = new CornerRadius(10), Background = Palette.Brush(FailedRed), Child = new FontIcon { Glyph = "\uE711", FontSize = 9, Foreground = Palette.Brush(Palette.Ground) } };
            Canvas.SetLeft(cross, (a.X + b.X) / 2 - 10);
            Canvas.SetTop(cross, (a.Y + b.Y) / 2 - 10);
            canvas.Children.Add(cross);
        }
    }

    /// A place a way starts, passes or ends at, on a raised tile; dashed when this pairing does not use it.
    void Node(string glyph, Point at, bool lit, string name)
    {
        var tile = new Border
        {
            Width = 52,
            Height = 52,
            CornerRadius = new CornerRadius(14),
            Background = Palette.Brush(lit ? Palette.Raised : Palette.Field),
            BorderBrush = lit ? null : Palette.Brush(Palette.Dim),
            BorderThickness = new Thickness(lit ? 0 : 1),
            Child = new FontIcon { Glyph = glyph, FontSize = 22, Foreground = Palette.Brush(lit ? Palette.Ink : Palette.Dim) },
        };
        ToolTipService.SetToolTip(tile, name);
        Canvas.SetLeft(tile, at.X - 26);
        Canvas.SetTop(tile, at.Y - 26);
        canvas.Children.Add(tile);
    }
}
