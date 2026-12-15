// Everything he can choose for one job, as cards (Choices.swift on the Mac): the one chosen is marked, and a click
// on another chooses it. The same picker is the body of the job's first-run screen and of its Settings page. It
// draws what the core lists, which the core says again whenever any of it changes, fetching included; what it
// decides is only how a card opens.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

/// Where a picker is shown.
enum ChoiceMode
{
    /// The first run: a choice is noted, and anything it has to fetch is fetched at the end.
    FirstRun,
    /// Settings: a change is asked about, then made at once.
    Settings,
}

sealed partial class ChoicePicker : StackPanel
{
    readonly Radio radio;
    readonly ChoiceJob job;
    readonly ChoiceMode mode;
    /// The card opened for something to be typed, by its choice's id.
    string? open;
    bool more;
    string? wrong;
    /// What each card typed into keeps while the cards are drawn again, by its choice's id.
    readonly Dictionary<string, ServiceEntry> entries = [];
    string shape = "";

    public ChoicePicker(Radio radio, ChoiceJob job, ChoiceMode mode)
    {
        this.radio = radio;
        this.job = job;
        this.mode = mode;
        Spacing = 10;
    }

    Choice[] All => radio.Settings?.Jobs.FirstOrDefault(j => j.Job == job)?.Choices ?? [];

    /// The computers that said no to what writes his summaries, each with why.
    DeskReachLine[] Refused => radio.View?.Intents.FirstOrDefault(i => i.Kind == IntentKind.Reads)?.Computers ?? [];

    public void Draw()
    {
        var all = All;
        var now = string.Join("\u0001", all.Select(c => $"{c}{c.Voices.Length}{string.Join(",", c.Asks.Select(a => a.Field))}"))
            + $"|{open}|{more}|{wrong}|{radio.Previewing}|{string.Join(",", Refused.Select(r => r.ToString()))}";
        if (now == shape) return;
        shape = now;
        foreach (var e in entries.Values) (e.Parent as Panel)?.Children.Remove(e);
        Children.Clear();
        foreach (var c in all.Where(c => more || !c.More || c.Chosen)) Children.Add(Card(c));
        if (!more && all.Any(c => c.More && !c.Chosen))
        {
            var services = new HyperlinkButton { Content = Radio.Said.MoreServices, FontWeight = FontWeights.SemiBold };
            services.Click += (_, _) => { more = true; Draw(); };
            Children.Add(services);
        }
        if (SettingsKit.Contact(radio.Settings?.Jobs.FirstOrDefault(j => j.Job == job)?.Contact) is { } contact) Children.Add(contact);
        if (wrong != null) Children.Add(SettingsKit.Wrong(wrong));
    }

    /// One choice as a card: a tick, what it is, a line about it, and what it needs under that when it is the one
    /// chosen or is being set up.
    FrameworkElement Card(Choice c)
    {
        var column = new StackPanel { Spacing = 10 };
        var head = new Grid { ColumnSpacing = 12 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.Children.Add(new FontIcon { Glyph = c.Chosen ? "\uEC61" : "\uEA3A", FontSize = 20, Foreground = c.Chosen ? Palette.Brush(Palette.Ink) : Palette.Brush(Palette.Dim), VerticalAlignment = VerticalAlignment.Center });
        var words = new StackPanel { Spacing = 2 };
        var name = new StackPanel { Orientation = c.Backup ? Orientation.Horizontal : Orientation.Vertical, Spacing = 6 };
        name.Children.Add(new TextBlock { Text = c.Title, TextWrapping = TextWrapping.Wrap, FontSize = 16, FontWeight = FontWeights.SemiBold });
        if (c.Backup)
            name.Children.Add(new Border { Child = new TextBlock { Text = Radio.Said.Backup, FontSize = 11, FontWeight = FontWeights.Bold }, Background = Palette.Brush(Palette.Raised), CornerRadius = new CornerRadius(9), Padding = new Thickness(6, 1, 6, 1), VerticalAlignment = VerticalAlignment.Center });
        words.Children.Add(name);
        if (c.Line.Length > 0) words.Children.Add(SettingsKit.Note(c.Line, 13));
        Grid.SetColumn(words, 1);
        head.Children.Add(words);
        var button = new Button { Content = head, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch, Background = Palette.Clear, BorderThickness = new Thickness(0), Padding = new Thickness(0) };
        AutomationProperties.SetName(button, c.Chosen ? $"{c.Title}, chosen" : c.Title);
        button.Click += (_, _) => Tapped(c);
        // Settings: which one hears him while the listening model gets ready, picked from the same list
        if (mode == ChoiceMode.Settings && (c.Backup || c.CanBackUp))
        {
            var menu = new MenuFlyout();
            var item = new MenuFlyoutItem { Text = c.Backup ? Radio.Said.StopBackup : Radio.Said.UseAsBackup };
            item.Click += (_, _) => Backup(c.Backup ? null : c.Id);
            menu.Items.Add(item);
            button.ContextFlyout = menu;
        }
        if (c.LicenseUrl is { } url)
        {
            var row = new Grid { ColumnSpacing = 16 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.Children.Add(button);
            var license = new HyperlinkButton { Content = "License \u2197", NavigateUri = new Uri(url), FontSize = 12, Padding = new Thickness(2, 4, 2, 4) };
            AutomationProperties.SetName(license, $"Open license for {c.Title} in browser");
            Grid.SetColumn(license, 1);
            row.Children.Add(license);
            column.Children.Add(row);
        }
        else column.Children.Add(button);
        if (c.Chosen || open == c.Id || c.State is ChoiceState.Working) Extra(c, column);
        return new Border
        {
            Child = column,
            Padding = new Thickness(14, 12, 14, 12),
            CornerRadius = new CornerRadius(8),
            Background = SettingsKit.Card,
            BorderThickness = new Thickness(c.Chosen ? 2 : 1),
            BorderBrush = c.Chosen ? Palette.Brush(Palette.Ink) : SettingsKit.Stroke,
        };
    }

    /// One that needs something typed opens for it. Otherwise the first run takes it at once (a model is only
    /// noted, and fetched at the end), and Settings asks first.
    async void Tapped(Choice c)
    {
        // one this computer cannot run says why on its card, and is not chosen; the one chosen is got ready by
        // the button on its card
        if (c.State is ChoiceState.CannotRun || c.Chosen) return;
        if (c.Place == ChoicePlace.Service && (c.Key || c.Asks.Length > 0))
        {
            open = open == c.Id ? null : c.Id;
            Draw();
            return;
        }
        if (mode == ChoiceMode.FirstRun) { Choose(c); return; }
        var megabytes = c.State switch { ChoiceState.NeedsDownload d => d.Megabytes, ChoiceState.Stale s => s.Megabytes, _ => (uint?)null };
        var question = AirbandRadioMethods.ChoiceQuestion(job, c.Title, megabytes);
        var dialog = new ContentDialog { XamlRoot = XamlRoot, Title = question.Title, PrimaryButtonText = question.Button, CloseButtonText = Radio.Said.Cancel, DefaultButton = ContentDialogButton.Primary };
        if (await SettingsKit.Ask(dialog) == ContentDialogResult.Primary) Choose(c);
    }

    void Choose(Choice c, string? key = null, Dictionary<string, string>? settings = null, Action<string?>? done = null)
    {
        wrong = null;
        radio.Choose(job, c.Id, key, settings ?? [], mode == ChoiceMode.FirstRun, problem =>
        {
            if (problem == null) open = null;
            else if (open != c.Id) wrong = problem;
            done?.Invoke(problem);
            Draw();
        });
    }

    void Backup(string? id)
    {
        wrong = null;
        open = null;
        radio.ChooseBackup(job, id, problem => { wrong = problem; Draw(); });
    }

    /// What a card shows under its name when it is the one chosen, or is being set up.
    void Extra(Choice c, StackPanel column)
    {
        // what leaves for whom: there before "Use it" or Continue agrees to it
        if (c.Sends is { } sends && (open == c.Id || c.Chosen)) column.Children.Add(SettingsKit.Note(sends));
        if (open == c.Id)
        {
            // what he is typing stays while the cards are drawn again
            if (!entries.TryGetValue(c.Id, out var entry))
                entries[c.Id] = entry = new ServiceEntry(radio, (key, settings, done) => Choose(c, key, settings, done));
            entry.Draw(c);
            column.Children.Add(entry);
            BackupButton(c, column);
        }
        else if (c.Backup) BackupButton(c, column);
        else if (c.State is ChoiceState.Working working) column.Children.Add(Fetching(working));
        else if (c.Chosen)
        {
            if (c.State is ChoiceState.Failed failed) column.Children.Add(SettingsKit.Wrong(failed.Why));
            if (c.State is ChoiceState.NotReady notReady) column.Children.Add(SettingsKit.Wrong(notReady.Why));
            // what gets it ready, in the core's words: a download, an update, another try
            if (c.Action is { } action)
            {
                var again = new HyperlinkButton { Content = action, FontWeight = FontWeights.SemiBold };
                again.Click += (_, _) => Choose(c);
                column.Children.Add(again);
            }
            if (job == ChoiceJob.Reads)
                foreach (var line in Refused)
                    if (line.State is DeskDelivery.Refused refused) column.Children.Add(SettingsKit.Wrong($"{line.Name}: {refused.Reason}"));
            if (c.Voices.Length > 0)
                column.Children.Add(new VoiceGrid(radio, c.Voices, c.Voice, voice => radio.ChooseVoice(voice.Name, problem => { wrong = problem; Draw(); })));
            var hear = job == ChoiceJob.Voice && c.Place == ChoicePlace.Service;
            if (hear || (c.Key && c.HasKey))
            {
                var row = new Grid();
                if (hear)
                {
                    var playing = radio.Previewing == Radio.OwnVoice;
                    var button = new HyperlinkButton { Content = playing ? Radio.Said.Stop : Radio.Said.HearIt, FontWeight = FontWeights.SemiBold };
                    button.Click += (_, _) =>
                    {
                        if (radio.Previewing == Radio.OwnVoice) radio.StopClip();
                        else radio.SampleVoice(problem => { wrong = problem; Draw(); });
                    };
                    row.Children.Add(button);
                }
                if (c.Key && c.HasKey)
                {
                    var change = new HyperlinkButton { Content = Radio.Said.ChangeKey, HorizontalAlignment = HorizontalAlignment.Right };
                    change.Click += (_, _) => { open = c.Id; Draw(); };
                    row.Children.Add(change);
                }
                column.Children.Add(row);
            }
        }
    }

    /// Settings, a listener that can hear him while the one he chose gets ready: the way to make it the backup,
    /// or to stop.
    void BackupButton(Choice c, StackPanel column)
    {
        if (mode != ChoiceMode.Settings || !(c.Backup || c.CanBackUp)) return;
        var button = new Button { Content = c.Backup ? Radio.Said.StopBackup : Radio.Said.UseAsBackup, HorizontalAlignment = HorizontalAlignment.Stretch, MinHeight = 40 };
        button.Click += (_, _) => Backup(c.Backup ? null : c.Id);
        column.Children.Add(button);
    }

    /// A model being fetched, inside its card: how far, and the way to stop it (what came is kept).
    FrameworkElement Fetching(ChoiceState.Working w)
    {
        var column = new StackPanel { Spacing = 6 };
        column.Children.Add(w.Fraction is { } f
            ? new ProgressBar { Value = f * 100, Maximum = 100 }
            : new ProgressBar { IsIndeterminate = true });
        var row = new Grid();
        row.Children.Add(SettingsKit.Note(w.Label));
        if (w.Fraction != null)
        {
            var stop = new HyperlinkButton { Content = Radio.Said.Stop, HorizontalAlignment = HorizontalAlignment.Right, Padding = new Thickness(4, 0, 4, 0) };
            stop.Click += (_, _) => { radio.Desk.StopModelFetch(); radio.Refresh(); };
            row.Children.Add(stop);
        }
        column.Children.Add(row);
        return column;
    }
}

/// What a service needs before it can be used: its key unless one is already kept, and anything else it is told.
/// "Use it" has the core try the key with its service first; a key that does not pass is not kept.
sealed partial class ServiceEntry : StackPanel
{
    readonly Radio radio;
    /// A new key if he typed one, and the settings he changed; calls back with what is wrong, or nothing.
    readonly Action<string?, Dictionary<string, string>, Action<string?>> use;
    readonly PasswordBox key = new() { MinHeight = 36 };
    readonly Dictionary<string, TextBox> asks = [];
    readonly Dictionary<string, string> told = [];
    bool more;
    bool checking;
    /// He asked to put in another key in place of the one kept. The kept one is never shown.
    bool replacing;
    string? wrong;
    Choice? choice;
    Button? go;
    bool Ready => choice != null && !checking && !(choice.Key && !(choice.HasKey && !replacing) && string.IsNullOrWhiteSpace(key.Password));

    public ServiceEntry(Radio radio, Action<string?, Dictionary<string, string>, Action<string?>> use)
    {
        this.radio = radio;
        this.use = use;
        Spacing = 10;
        // only the button follows what he types: drawing the card again would take the box from under him
        key.PasswordChanged += (_, _) => { if (go != null) go.IsEnabled = Ready; };
    }

    static readonly string voiceSetting = AirbandRadioMethods.VoiceSetting();

    public void Draw(Choice c)
    {
        choice = c;
        foreach (var box in asks.Values) (box.Parent as Panel)?.Children.Remove(box);
        (key.Parent as Panel)?.Children.Remove(key);
        Children.Clear();
        var kept = c.HasKey && !replacing;
        if (c.Voices.Length > 0)
            Children.Add(new VoiceGrid(radio, c.Voices, told.GetValueOrDefault(voiceSetting) ?? c.Voice, v => { told[voiceSetting] = v.Name; Draw(c); }));
        if (c.Key)
        {
            if (kept)
            {
                var row = new Grid();
                row.Children.Add(new TextBlock { Text = Radio.Said.KeyKept, Foreground = SettingsKit.Quiet, VerticalAlignment = VerticalAlignment.Center });
                var change = new HyperlinkButton { Content = Radio.Said.ChangeKey, HorizontalAlignment = HorizontalAlignment.Right };
                change.Click += (_, _) => { replacing = true; Draw(c); key.Focus(FocusState.Programmatic); };
                row.Children.Add(change);
                Children.Add(row);
            }
            else
            {
                key.PlaceholderText = c.KeyName;
                AutomationProperties.SetName(key, c.KeyName);
                Children.Add(key);
            }
        }
        var questions = c.Asks.Where(a => c.Voices.Length == 0 || a.Field != voiceSetting).ToArray();
        if (questions.Length > 0)
        {
            if (more)
                foreach (var ask in questions)
                {
                    if (!asks.TryGetValue(ask.Field, out var box))
                    {
                        asks[ask.Field] = box = new TextBox { PlaceholderText = ask.Usual.Length == 0 ? ask.Question : $"{ask.Question}: {ask.Usual}", IsSpellCheckEnabled = false };
                        AutomationProperties.SetName(box, ask.Question);
                        var field = ask.Field;
                        box.TextChanged += (_, _) => told[field] = box.Text;
                    }
                    Children.Add(box);
                }
            else
            {
                var open = new HyperlinkButton { Content = Radio.Said.MoreSettings };
                open.Click += (_, _) => { more = true; Draw(c); };
                Children.Add(open);
            }
        }
        var words = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        words.Children.Add(new TextBlock { Text = Radio.Said.UseIt });
        if (checking) words.Children.Add(new ProgressRing { IsActive = true, Width = 16, Height = 16 });
        var button = go = new Button { Content = words, Style = (Style)Application.Current.Resources["AccentButtonStyle"], HorizontalAlignment = HorizontalAlignment.Stretch, MinHeight = 40, IsEnabled = Ready };
        AutomationProperties.SetName(button, Radio.Said.UseIt);
        button.Click += (_, _) => Try(c);
        Children.Add(button);
        if (wrong != null) Children.Add(SettingsKit.Wrong(wrong));
    }

    /// Have the key tried and, if it passes, kept and the service used.
    void Try(Choice c)
    {
        (checking, wrong) = (true, null);
        Draw(c);
        var fresh = key.Password.Trim();
        use(fresh.Length == 0 ? null : fresh, told.Where(t => !string.IsNullOrWhiteSpace(t.Value)).ToDictionary(), problem =>
        {
            (checking, wrong) = (false, problem);
            if (problem == null) { key.Password = ""; replacing = false; }
            if (choice != null) Draw(choice);
            // what came of trying the key is under the button: brought into view once it is laid out
            if (problem != null) DispatcherQueue.TryEnqueue(() => StartBringIntoView(new BringIntoViewOptions { VerticalAlignmentRatio = 0.2 }));
        });
    }
}

/// A few voices to choose from: a tile each, with a clip to hear first where there is one, fetched from where
/// each is published, so it plays before anything is downloaded or any key is given.
sealed partial class VoiceGrid : Grid
{
    public VoiceGrid(Radio radio, VoiceChoice[] choices, string chosen, Action<VoiceChoice> pick)
    {
        ColumnSpacing = 8;
        RowSpacing = 8;
        ColumnDefinitions.Add(new ColumnDefinition());
        ColumnDefinitions.Add(new ColumnDefinition());
        for (var i = 0; i < choices.Length; i++)
        {
            if (i % 2 == 0) RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            var choice = choices[i];
            var on = chosen == choice.Name;
            var ink = Palette.Brush(on ? Palette.Ground : Palette.Ink);
            var tile = new Grid { ColumnSpacing = 8, Padding = new Thickness(10, 8, 10, 8), CornerRadius = new CornerRadius(10), Background = Palette.Brush(on ? Palette.Ink : Palette.Raised) };
            tile.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            tile.ColumnDefinitions.Add(new ColumnDefinition());
            if (choice.Preview.Length > 0)
            {
                var playing = radio.Previewing == choice.Name;
                var hear = new Button { Content = new FontIcon { Glyph = playing ? "\uE71A" : "\uE768", FontSize = 16, Foreground = ink }, Background = Palette.Clear, BorderThickness = new Thickness(0), Padding = new Thickness(4) };
                AutomationProperties.SetName(hear, $"{(playing ? Radio.Said.Stop : Radio.Said.Hear)} {choice.Label}");
                hear.Click += (_, _) => radio.Preview(choice);
                tile.Children.Add(hear);
            }
            var words = new StackPanel();
            words.Children.Add(new TextBlock { Text = choice.Label, FontWeight = FontWeights.SemiBold, Foreground = ink });
            if (choice.About.Length > 0) words.Children.Add(new TextBlock { Text = choice.About, FontSize = 12, Foreground = ink, TextTrimming = TextTrimming.CharacterEllipsis });
            var take = new Button { Content = words, Background = Palette.Clear, BorderThickness = new Thickness(0), HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Left, Padding = new Thickness(0) };
            AutomationProperties.SetName(take, on ? $"{choice.Label}, chosen" : choice.Label);
            take.Click += (_, _) => pick(choice);
            Grid.SetColumn(take, 1);
            tile.Children.Add(take);
            Grid.SetRow(tile, i / 2);
            Grid.SetColumn(tile, i % 2);
            Children.Add(tile);
        }
    }
}

/// The coding tools he uses: one is chosen on the first run (`single`), and more are added in Settings. When
/// several can write his summaries with their sign-in and none is chosen for it, he is asked which.
sealed partial class ToolsPicker : StackPanel
{
    readonly Radio radio;
    readonly bool single;
    string shape = "";
    bool asking;
    /// He closed the question without choosing: not asked again while this page is open.
    bool declined;

    public ToolsPicker(Radio radio, bool single)
    {
        this.radio = radio;
        this.single = single;
        Spacing = 10;
    }

    public void Draw()
    {
        var s = radio.Settings;
        var tools = s?.CodingTools ?? [];
        var now = string.Join(",", tools.Select(t => t.Id)) + "|" + string.Join(",", s?.Tools ?? []);
        if (now != shape)
        {
            shape = now;
            Children.Clear();
            foreach (var tool in tools)
            {
                var on = radio.Tools.Contains(tool.Id);
                var head = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
                head.Children.Add(new FontIcon { Glyph = on ? "\uEC61" : "\uEA3A", FontSize = 20, Foreground = Palette.Brush(on ? Palette.Ink : Palette.Dim) });
                // the tool's own mark, as its agents' rows show it (AgentMarks.Drawn.cs)
                if (AgentMarks.Drawn(tool.Id, 24, Palette.Ink) is { } mark) head.Children.Add(mark);
                head.Children.Add(new TextBlock { Text = tool.Name, FontSize = 16, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center });
                var button = new Button
                {
                    Content = head,
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    HorizontalContentAlignment = HorizontalAlignment.Left,
                    Padding = new Thickness(14, 12, 14, 12),
                    CornerRadius = new CornerRadius(8),
                    Background = SettingsKit.Card,
                    BorderThickness = new Thickness(on ? 2 : 1),
                    BorderBrush = on ? Palette.Brush(Palette.Ink) : SettingsKit.Stroke,
                };
                AutomationProperties.SetName(button, on ? $"{tool.Name}, chosen" : tool.Name);
                button.Click += (_, _) =>
                {
                    // the core keeps the last one: he always uses some coding tool
                    radio.Tools = single ? [tool.Id] : on ? radio.Tools.Where(t => t != tool.Id).ToArray() : [.. radio.Tools, tool.Id];
                };
                Children.Add(button);
            }
            if (SettingsKit.Contact(s?.ToolsContact) is { } contact) Children.Add(contact);
        }
        if (!single && s?.SummaryTool.Ask == true && !asking && !declined) AskSignIn(s);
    }

    /// Several of his tools can write his summaries with their sign-in, and none is chosen: which?
    async void AskSignIn(DeskSettings s)
    {
        if (XamlRoot == null) return;
        asking = true;
        var list = new StackPanel { Spacing = 6 };
        var dialog = new ContentDialog { XamlRoot = XamlRoot, Title = Radio.Said.WhichSignIn, Content = list, CloseButtonText = Radio.Said.Cancel };
        foreach (var tool in s.CodingTools.Where(t => s.SummaryTool.Can.Contains(t.Id)))
        {
            var b = new Button { Content = tool.Name, HorizontalAlignment = HorizontalAlignment.Stretch };
            b.Click += (_, _) => { radio.SetSummaryTool(tool.Id); dialog.Hide(); };
            list.Children.Add(b);
        }
        if (await SettingsKit.Ask(dialog) == ContentDialogResult.None && radio.Settings?.SummaryTool.Ask == true) declined = true;
        asking = false;
    }
}
