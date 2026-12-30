// The first run (Onboarding.swift on the Mac), over the whole window the first time the app opens, until he has
// been through it. First the coding agent he uses most; then a screen for each job the core lists (what writes his
// summaries, what listens, what speaks), each with the same picker as its Settings page and a choice already
// made; the last screen puts airband on his computer and pairs the two. Nothing is downloaded until he has been
// through them. Which screen he is on, how many there are and what its buttons do are the core's
// (`DeskSettings.firstRun`).
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.ApplicationModel.DataTransfer;

namespace Airband;

sealed partial class FirstRunPanel : Grid
{
    /// Kept once he has been through it: it is not shown again.
    static readonly string done = Path.Combine(Radio.Folder, "first-run-done");
    /// He has not been through the first run yet.
    public static bool Due => !File.Exists(done);

    readonly Radio radio;
    readonly StackPanel steps = new() { Orientation = Orientation.Horizontal, Spacing = 6, Margin = new Thickness(0, 18, 0, 20) };
    readonly StackPanel page = new() { Spacing = 16, Padding = new Thickness(0, 0, 0, 16) };
    readonly ScrollViewer scroll;
    readonly TextBlock wrong = SettingsKit.Wrong("");
    readonly Button go = new() { HorizontalAlignment = HorizontalAlignment.Stretch, MinHeight = 52, CornerRadius = new CornerRadius(14), FontSize = 17, FontWeight = FontWeights.SemiBold };
    readonly HyperlinkButton back = new() { Content = Radio.Said.Back };
    readonly HyperlinkButton paste = new() { Content = Radio.Wording.PasteLink, HorizontalAlignment = HorizontalAlignment.Right };
    /// On the last screen, for someone with no computer to pair yet: at its foot, where it is always in view.
    readonly HyperlinkButton demo = new() { Content = Radio.Wording.TryDemo, HorizontalAlignment = HorizontalAlignment.Right, Visibility = Visibility.Collapsed };
    ToolsPicker? tools;
    ChoicePicker? picker;
    /// The screen drawn, by its place: drawn anew only when he moves.
    uint? drawnAt;
    bool finishing;
    /// The main button pastes the link now, and says so.
    bool? goPastes;

    /// It is open, and the core has been told so.
    public bool Open { get; private set; }

    public FirstRunPanel(Radio radio)
    {
        this.radio = radio;
        Background = Palette.Brush(Palette.Ground);
        var column = new Grid { MaxWidth = 560, Padding = new Thickness(24, 0, 24, 16) };
        column.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        column.RowDefinitions.Add(new RowDefinition());
        column.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        column.Children.Add(steps);
        scroll = new ScrollViewer { Content = page, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        SetRow(scroll, 1);
        column.Children.Add(scroll);
        var foot = new StackPanel { Spacing = 10 };
        foot.Children.Add(wrong);
        go.Click += (_, _) => Next();
        foot.Children.Add(go);
        var links = new Grid { MinHeight = 30 };
        back.Click += (_, _) => { radio.Desk.FirstRunBack(); radio.Refresh(); };
        paste.Click += async (_, _) => await Paste();
        links.Children.Add(back);
        links.Children.Add(paste);
        demo.Click += (_, _) => radio.TryDemo();
        links.Children.Add(demo);
        foot.Children.Add(links);
        SetUpJoin(foot);
        SetRow(foot, 2);
        column.Children.Add(foot);
        Children.Add(column);
    }

    /// Open it at its first screen (in development, AIRBAND_DEV_STEP opens another, for a picture of it).
    public void Show()
    {
        if (Open) return;
        Open = true;
        finishing = false;
        drawnAt = null;
        uint.TryParse(Environment.GetEnvironmentVariable("AIRBAND_DEV_STEP"), out var at);
        radio.Desk.FirstRunOpen(at);
        radio.Refresh();
    }

    public void Draw()
    {
        if (!Open || radio.Settings?.FirstRun is not { } run) return;
        // paired on the computer's screen, by a link or in the demo: fetch what he chose and finish
        if (run.Done) { Finish(); return; }
        // set up from his phone: the code fills the screen until his computers have paired this PC
        if (joining) { Ways(); return; }
        steps.Visibility = go.Visibility = Visibility.Visible;
        steps.Children.Clear();
        for (var i = 0u; i < run.Steps; i++)
            steps.Children.Add(new Border { Height = 4, Width = Math.Max(24, 500.0 / run.Steps - 6), CornerRadius = new CornerRadius(2), Background = Palette.Brush(i <= run.At ? Palette.Ink : Palette.Raised) });
        AutomationProperties.SetName(steps, $"{run.At + 1} / {run.Steps}");
        if (drawnAt != run.At)
        {
            drawnAt = run.At;
            wrong.Text = "";
            LeaveJoin();
            page.Children.Clear();
            demo.Visibility = Visibility.Collapsed;
            (tools, picker) = (null, null);
            switch (run.Page)
            {
                case FirstRunPage.Tools:
                    page.Children.Add(SettingsKit.Headline(Radio.Said.ToolsHeadline, 30));
                    page.Children.Add(new TextBlock { Text = Radio.Said.ToolsFirst, FontSize = 16, Foreground = Palette.Brush(Palette.Soft), TextWrapping = TextWrapping.Wrap });
                    page.Children.Add(tools = new ToolsPicker(radio, true));
                    break;
                case FirstRunPage.Job j:
                    var words = AirbandRadioMethods.JobWords(j.JobValue);
                    page.Children.Add(SettingsKit.Headline(words.Headline, 30));
                    page.Children.Add(new TextBlock { Text = words.Label, FontSize = 14, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet) });
                    page.Children.Add(picker = new ChoicePicker(radio, j.JobValue, ChoiceMode.FirstRun));
                    break;
                default:
                    Computer(run.Computer);
                    break;
            }
            if (scroll.IsLoaded) scroll.ChangeView(null, 0, null, true);
        }
        tools?.Draw();
        picker?.Draw();
        // a desktop has no camera: where a phone scans the code, the main button pastes the link
        var scan = run.Go == FirstRunGo.Scan;
        // with the clipboard's mark, as the phone's has the scanner's on the same button
        if (goPastes != scan)
        {
            goPastes = scan;
            go.Content = scan ? PasteWords() : Radio.Said.GoOn;
            AutomationProperties.SetName(go, scan ? Radio.Wording.PasteLink : Radio.Said.GoOn);
        }
        go.IsEnabled = run.CanGo;
        go.Style = (Style)Application.Current.Resources[run.CanGo ? "AccentButtonStyle" : "DefaultButtonStyle"];
        back.Visibility = run.Back ? Visibility.Visible : Visibility.Collapsed;
        paste.Visibility = run.Paste && !scan ? Visibility.Visible : Visibility.Collapsed;
        Ways();
    }

    static StackPanel PasteWords()
    {
        var words = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
        words.Children.Add(new FontIcon { Glyph = "", FontSize = 18 });
        words.Children.Add(new TextBlock { Text = Radio.Wording.PasteLink });
        return words;
    }

    /// The last screen: put airband on his computer, then paste the link it shows.
    void Computer(ComputerSetup setup)
    {
        page.Children.Add(SettingsKit.Headline(Radio.Said.ComputerHeadline, 30));
        page.Children.Add(new TextBlock { Text = setup.Open, FontSize = 16, Foreground = Palette.Brush(Palette.Soft), TextWrapping = TextWrapping.Wrap });
        var site = new StackPanel { Spacing = 14 };
        site.Children.Add(new TextBlock { Text = setup.CommandLabel, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet) });
        site.Children.Add(new TextBlock { Text = setup.Command, FontSize = 14, FontWeight = FontWeights.Medium, FontFamily = new FontFamily("Cascadia Mono, Consolas"), Foreground = Palette.Brush(Palette.Signal), TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true });
        var buttons = new Grid { ColumnSpacing = 8 };
        buttons.ColumnDefinitions.Add(new ColumnDefinition());
        buttons.ColumnDefinitions.Add(new ColumnDefinition());
        var copy = new Button { Content = Radio.Said.Copy, HorizontalAlignment = HorizontalAlignment.Stretch, MinHeight = 40 };
        copy.Click += (_, _) => { SettingsKit.Copy(setup.Command); copy.Content = Radio.Said.Copied; };
        var openIt = new Button { Content = Radio.Said.OpenSite, HorizontalAlignment = HorizontalAlignment.Stretch, MinHeight = 40 };
        openIt.Click += async (_, _) => await Windows.System.Launcher.LaunchUriAsync(new Uri(Radio.Said.SiteAt));
        SetColumn(openIt, 1);
        buttons.Children.Add(copy);
        buttons.Children.Add(openIt);
        site.Children.Add(buttons);
        site.Children.Add(new Border { Height = 1, Background = Palette.Brush(Palette.Raised) });
        var altRow = new Grid { ColumnSpacing = 10 };
        altRow.ColumnDefinitions.Add(new ColumnDefinition());
        altRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var altText = new StackPanel { Spacing = 4 };
        altText.Children.Add(new TextBlock { Text = setup.AltCommandLabel, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = Palette.Brush(Palette.Quiet) });
        altText.Children.Add(new TextBlock { Text = setup.AltCommand, FontSize = 13, FontWeight = FontWeights.Medium, FontFamily = new FontFamily("Cascadia Mono, Consolas"), Foreground = Palette.Brush(Palette.Signal), TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true });
        var altCopy = new Button { Content = Radio.Said.Copy, MinHeight = 34, VerticalAlignment = VerticalAlignment.Center };
        altCopy.Click += (_, _) => { SettingsKit.Copy(setup.AltCommand); altCopy.Content = Radio.Said.Copied; };
        SetColumn(altCopy, 1);
        altRow.Children.Add(altText);
        altRow.Children.Add(altCopy);
        site.Children.Add(altRow);
        page.Children.Add(new Border { Child = site, Padding = new Thickness(16), CornerRadius = new CornerRadius(16), Background = Palette.Brush(Palette.Card), BorderBrush = Palette.Brush(Palette.Raised), BorderThickness = new Thickness(1) });
        page.Children.Add(new TextBlock { Text = setup.Then, FontSize = 15, Foreground = Palette.Brush(Palette.Soft), TextWrapping = TextWrapping.Wrap });
        if (setup.ToolNote is { } note)
            page.Children.Add(new TextBlock { Text = note, FontSize = 14, Foreground = Palette.Brush(Palette.Quiet), TextWrapping = TextWrapping.Wrap });
        // or, with airband on his phone already, the code for it beside Paste link
        JoinBeside();
        demo.Visibility = Visibility.Visible;
    }

    void Next()
    {
        wrong.Text = "";
        switch (radio.Desk.FirstRunGo())
        {
            case FirstRunNext.Moved: radio.Refresh(); break;
            case FirstRunNext.Finish: Finish(); break;
            case FirstRunNext.Scan: _ = Paste(); break;
        }
    }

    /// Pair with the link on the clipboard. What is wrong with it is the core's to say, under the button.
    async Task Paste()
    {
        var content = Clipboard.GetContent();
        var text = content.Contains(StandardDataFormats.Text) ? await content.GetTextAsync() : "";
        wrong.Text = radio.Pair(text) ?? "";
    }

    /// Ask once to download what he chose that runs here, with its size, then close.
    async void Finish()
    {
        if (finishing) return;
        finishing = true;
        radio.Refresh();
        if (radio.Settings?.Downloads is { } ask)
        {
            var dialog = new ContentDialog { XamlRoot = XamlRoot, Title = ask.Title, PrimaryButtonText = ask.Button, CloseButtonText = Radio.Said.NotNow, DefaultButton = ContentDialogButton.Primary };
            // not now: each card in Settings offers its download
            if (await SettingsKit.Ask(dialog) != ContentDialogResult.Primary) { Close(); return; }
        }
        // fetched one after another while he uses the app; what goes wrong is told where he is then (the problem
        // bar, or the pairing screen before he has paired)
        radio.FinishChoices(wrong => { if (wrong != null) radio.Say(wrong); });
        Close();
    }

    /// A download that failed or was put off does not keep him out: what he chose stays chosen and its card says
    /// how it stands.
    void Close()
    {
        try { File.WriteAllText(done, ""); }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
        Open = false;
        LeaveJoin();
        (joining, join, middle) = (false, null, null);
        page.Children.Clear();
        (tools, picker, drawnAt) = (null, null, null);
        radio.Desk.FirstRunClose();
        radio.Refresh();
    }
}
