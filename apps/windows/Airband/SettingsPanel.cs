// Settings (Settings.swift on the Mac), opened from the Settings item at the foot of the list, or Ctrl+, : a page
// in place of the chat, as Windows' own apps have it, with each of its pages opening in the same place under a
// breadcrumb. While it is open the core says what its choices show (`view.settings`); the core is told when it
// opens and closes.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.Windows.AppNotifications;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.ApplicationModel.DataTransfer;

namespace Airband;

sealed partial class SettingsPanel : Grid
{
    /// A page of Settings: the list itself, or one it opens.
    enum Page { Main, Job, Brief, Tools, Connection, Accounts, Clients, Acknowledgments }

    readonly Radio radio;
    readonly BreadcrumbBar crumbs = new();
    readonly StackPanel body = new() { Spacing = 6, Padding = new Thickness(0, 0, 0, 32) };
    readonly ScrollViewer scroll;
    readonly Button close = new() { Content = new FontIcon { Glyph = "\uE711", FontSize = 14 }, VerticalAlignment = VerticalAlignment.Center };
    Page page = Page.Main;
    ChoiceJob job;
    string shape = "";
    // the pages' own parts, kept while the page is open so what he typed or opened stays as it is
    ChoicePicker? picker;
    ToolsPicker? tools;
    BriefPage? brief;
    ConnectionPage? connection;
    AccountsPage? accounts;
    ClientsPage? clients;
    /// What was wrong with the link he pasted here, under the way to pair, as the Mac's Settings shows it.
    readonly TextBlock pairWrong = PairingPanel.Told();

    /// It is open, and the core has been told so.
    public bool Open { get; private set; }
    /// He closed it (with its button before he has paired, when there is no list to go back to), or paired from it.
    public event Action? Closing;

    public SettingsPanel(Radio radio)
    {
        this.radio = radio;
        RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        RowDefinitions.Add(new RowDefinition());
        var top = new Grid { Padding = new Thickness(28, 12, 20, 8), ColumnSpacing = 12 };
        top.ColumnDefinitions.Add(new ColumnDefinition());
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        crumbs.ItemClicked += (_, e) => { if (e.Index == 0) Go(Page.Main); };
        top.Children.Add(crumbs);
        AutomationProperties.SetName(close, $"{Radio.Said.Close} {Radio.Said.Settings}");
        ToolTipService.SetToolTip(close, Radio.Said.Close);
        close.Click += (_, _) => Closing?.Invoke();
        Grid.SetColumn(close, 1);
        top.Children.Add(close);
        Children.Add(top);
        var column = new Grid { MaxWidth = 760, HorizontalAlignment = HorizontalAlignment.Stretch, Padding = new Thickness(28, 0, 28, 0) };
        column.Children.Add(body);
        scroll = new ScrollViewer { Content = column, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        SetRow(scroll, 1);
        Children.Add(scroll);
        // The scroll's content is laid out at the width it asks for, then centred: a page whose rows ask for little
        // (a list still loading, a few short lines) would be a narrow column set off to the right and overflowing it.
        // The column is the page's width up to its most, whatever is on it.
        scroll.SizeChanged += (_, e) => column.Width = Math.Min(column.MaxWidth, e.NewSize.Width);
    }

    /// Open it on its list, telling the core. In development, AIRBAND_DEV_PAGE opens one of its pages
    /// (Connection, Accounts, Brief, Tools, Acknowledgments, or a job's: Reads, Ears, Voice), for a picture of it.
    public void Show()
    {
        if (Open) return;
        Open = true;
        page = Page.Main;
        shape = "";
        radio.SettingsShown(true);
        var dev = Environment.GetEnvironmentVariable("AIRBAND_DEV_PAGE");
        if (Enum.TryParse<ChoiceJob>(dev, out var devJob)) Go(Page.Job, devJob);
        else if (Enum.TryParse<Page>(dev, out var devPage)) Go(devPage);
    }

    /// Close it, and any page of it that told the core it was open.
    public void Hide()
    {
        if (!Open) return;
        Leave();
        Open = false;
        radio.SettingsShown(false);
    }

    void Go(Page to, ChoiceJob? job = null)
    {
        Leave();
        page = to;
        if (job is { } j) this.job = j;
        shape = "";
        if (scroll.IsLoaded) scroll.ChangeView(null, 0, null, true);
        switch (to)
        {
            case Page.Job: picker = new ChoicePicker(radio, this.job, ChoiceMode.Settings); break;
            case Page.Tools: tools = new ToolsPicker(radio, false); break;
            case Page.Brief: brief = new BriefPage(radio); break;
            case Page.Connection: connection = new ConnectionPage(radio); break;
            case Page.Accounts: accounts = new AccountsPage(radio); break;
            case Page.Clients: clients = new ClientsPage(radio); break;
        }
        Draw();
        // what the page asks of the core once it is up: the core says what changed, and the page is drawn again
        connection?.Opened();
        if (to == Page.Accounts) radio.LoadAccounts(false);
        clients?.Load();
    }

    /// The page he is leaving: the connection page tells the core it closed.
    void Leave()
    {
        connection?.Close();
        (picker, tools, brief, connection, accounts, clients) = (null, null, null, null, null, null);
    }

    public void Draw()
    {
        if (!Open || radio.View is not { } view) return;
        close.Visibility = view.Paired ? Visibility.Collapsed : Visibility.Visible;
        var title = page switch
        {
            Page.Main => null,
            Page.Job => AirbandRadioMethods.JobWords(job).Title,
            Page.Brief => Radio.Said.SummaryBrief,
            Page.Tools => Radio.Said.CodingAgents,
            Page.Connection => Radio.Said.Connection,
            Page.Accounts => Radio.Said.Accounts,
            Page.Clients => Radio.Joining.Clients,
            _ => Radio.Said.Acknowledgments,
        };
        crumbs.ItemsSource = title == null ? new[] { Radio.Said.Settings } : new[] { Radio.Said.Settings, title };
        switch (page)
        {
            case Page.Main: Main(view); break;
            case Page.Job: Once(() => { body.Children.Add(SettingsKit.Headline(AirbandRadioMethods.JobWords(job).Headline)); body.Children.Add(picker!); }); picker!.Draw(); break;
            case Page.Tools:
                Once(() =>
                {
                    body.Children.Add(SettingsKit.Headline(Radio.Said.ToolsHeadline));
                    body.Children.Add(SettingsKit.Note(Radio.Said.ToolsCheck, 15));
                    body.Children.Add(tools!);
                });
                tools!.Draw();
                break;
            case Page.Brief: Once(() => body.Children.Add(brief!)); brief!.Draw(); break;
            case Page.Connection: Once(() => body.Children.Add(connection!)); connection!.Draw(); break;
            case Page.Accounts: Once(() => body.Children.Add(accounts!)); accounts!.Draw(); break;
            case Page.Clients: Once(() => body.Children.Add(clients!)); break;
            case Page.Acknowledgments:
                Once(() =>
                {
                    foreach (var line in AirbandRadioMethods.Acknowledgments())
                        body.Children.Add(SettingsKit.Box(new TextBlock { Text = line, TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true }));
                });
                break;
        }
    }

    /// A page whose parts draw themselves: laid out once.
    void Once(Action build)
    {
        if (shape == page.ToString()) return;
        shape = page.ToString();
        body.Children.Clear();
        build();
    }

    // The list itself.

    void Main(DeskView view)
    {
        var s = view.Settings;
        var computers = view.Stations;
        var now = string.Join("|", s?.Jobs.Select(j => j.Job + j.Chosen) ?? [], string.Join(",", s?.Tools ?? []), s?.Peers, s?.PeersStart, s?.PeersMove, ShowWhole.On, view.Demo, view.Paired,
            view.SeveralComputers, view.MainComputer, string.Join(",", computers.Select(c => c.Id + c.Name + c.Picture)), s?.Contact, Notifications());
        if (now == shape) return;
        shape = now;
        body.Children.Clear();

        // one row for each job the core lists, opening the same picker the first run showed; what writes the
        // summaries sits last, right above how it is told to write them
        var jobs = (s?.Jobs ?? []).OrderBy(j => j.Job == ChoiceJob.Reads ? 1 : 0).ToArray();
        foreach (var j in jobs)
        {
            var words = AirbandRadioMethods.JobWords(j.Job);
            body.Children.Add(SettingsKit.Link(words.Title, j.Chosen, () => Go(Page.Job, j.Job), JobGlyph(j.Job)));
        }
        body.Children.Add(SettingsKit.Link(Radio.Said.SummaryBrief, "", () => Go(Page.Brief), "\uE8A5"));
        body.Children.Add(SettingsKit.Row(Radio.SoundWording.PauseMusic, Radio.SoundWording.PauseMusicNote, SettingsKit.Switch(Radio.SoundWording.PauseMusic, OtherSound.PausesMusic, on => OtherSound.PausesMusic = on), "\uE769"));

        body.Children.Add(SettingsKit.Heading(Radio.Said.CodingAgents));
        var used = (s?.CodingTools ?? []).Where(t => s!.Tools.Contains(t.Id)).Select(t => t.Name);
        body.Children.Add(SettingsKit.Link(Radio.Said.CodingAgents, string.Join(", ", used), () => Go(Page.Tools), "\uE943"));
        body.Children.Add(SettingsKit.Row(Radio.Said.ShowWhole, Radio.Said.ShowWholeNote, SettingsKit.Switch(Radio.Said.ShowWhole, ShowWhole.On, on => ShowWhole.On = on), "\uE8A4"));
        Outside();

        if (computers.Length > 0 && !view.Demo && s != null)
        {
            body.Children.Add(SettingsKit.Heading(Radio.Said.Experimental));
            // off until he turns it on; on, his computers are introduced to each other
            body.Children.Add(SettingsKit.Row(Radio.Said.Peers, null, SettingsKit.Switch(Radio.Said.Peers, s.Peers, radio.SetPeers), "\uE8F2"));
            // off until he turns it on; on, an agent there is started without a card (his chat still says so)
            if (s.Peers) body.Children.Add(SettingsKit.Row(Radio.Said.PeersStart, null, SettingsKit.Switch(Radio.Said.PeersStart, s.PeersStart, radio.SetPeersStart), "\uE768"));
            // off until he turns it on; on, a session can be moved from one computer to another
            if (s.Peers) body.Children.Add(SettingsKit.Row(Radio.Said.PeersMove, null, SettingsKit.Switch(Radio.Said.PeersMove, s.PeersMove, radio.SetPeersMove), "\uE8AB"));
        }

        Computers(view);

        if (view.Paired && !view.Demo)
        {
            body.Children.Add(SettingsKit.Heading(Radio.Said.Connection));
            body.Children.Add(SettingsKit.Link(Radio.Said.Connection, "", () => Go(Page.Connection), "\uE701"));
            body.Children.Add(SettingsKit.Link(Radio.Said.Accounts, "", () => Go(Page.Accounts), "\uE77B"));
            // every phone and app paired with his computers, below Connection and Accounts
            body.Children.Add(SettingsKit.Link(Radio.Joining.Clients, "", () => Go(Page.Clients), "\uE8EA"));
            if (!Notifications())
            {
                var turnOn = new Button { Content = Radio.Said.SystemSettings };
                turnOn.Click += async (_, _) => await Windows.System.Launcher.LaunchUriAsync(new Uri("ms-settings:notifications"));
                body.Children.Add(SettingsKit.Row(Radio.Said.NotificationsOff, null, turnOn, "\uEA8F"));
            }
        }

        if (s?.Contact is { } ways)
        {
            body.Children.Add(SettingsKit.Heading(Radio.Said.Support));
            body.Children.Add(SettingsKit.Support(ways));
        }

        body.Children.Add(SettingsKit.Heading(Radio.Said.About));
        var links = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        links.Children.Add(new HyperlinkButton { Content = Radio.Said.Privacy, NavigateUri = new Uri(Radio.Said.PrivacyAt) });
        links.Children.Add(new HyperlinkButton { Content = Radio.Said.Terms, NavigateUri = new Uri(Radio.Said.TermsAt) });
        var thanks = new HyperlinkButton { Content = Radio.Said.Acknowledgments };
        thanks.Click += (_, _) => Go(Page.Acknowledgments);
        links.Children.Add(thanks);
        body.Children.Add(links);
    }

    static string JobGlyph(ChoiceJob job) => job switch
    {
        ChoiceJob.Ears => "\uE720",
        ChoiceJob.Voice => "\uE767",
        _ => "\uE8BD",
    };

    /// Windows lets this app show notifications.
    static bool Notifications()
    {
        try { return AppNotificationManager.Default.Setting == AppNotificationSetting.Enabled; }
        catch (Exception e) when (e is System.Runtime.InteropServices.COMException or InvalidOperationException) { return true; }
    }

    /// His computers, each with its picture and the way to forget it, the one new agents start on, and the way to
    /// pair another under them.
    void Computers(DeskView view)
    {
        body.Children.Add(SettingsKit.Heading(Radio.Said.Computers));
        var computers = view.Stations;
        if (view.SeveralComputers)
        {
            var main = new ComboBox { MinWidth = 200 };
            AutomationProperties.SetName(main, Radio.Said.MainComputer);
            if (view.MainComputer == null) main.Items.Add(new ComboBoxItem { Content = Radio.Said.NotChosen, Tag = "" });
            foreach (var c in computers) main.Items.Add(new ComboBoxItem { Content = Labelled(c), Tag = c.Id });
            main.SelectedItem = main.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == (view.MainComputer ?? ""));
            main.SelectionChanged += (_, _) => { if (main.SelectedItem is ComboBoxItem { Tag: string id } && id != view.MainComputer) radio.SetMainComputer(id); };
            body.Children.Add(SettingsKit.Row(Radio.Said.MainComputer, Radio.Said.MainComputerNote, main, "\uE80F"));
        }
        var pictures = AirbandRadioMethods.ComputerPictures();
        foreach (var c in computers)
        {
            var controls = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            var picture = new DropDownButton { Content = new FontIcon { Glyph = SettingsKit.Glyph(c.Picture), FontSize = 16 } };
            AutomationProperties.SetName(picture, $"{Radio.Said.Picture}, {c.Name}");
            var menu = new MenuFlyout();
            var fun = false;
            foreach (var p in pictures)
            {
                // the computers, then a line, then the fun ones
                if (p.Fun && !fun) menu.Items.Add(new MenuFlyoutSeparator());
                fun = p.Fun;
                var item = new ToggleMenuFlyoutItem { Text = p.Name, Icon = new FontIcon { Glyph = SettingsKit.Glyph(p.Picture) }, IsChecked = p.Picture == c.Picture };
                item.Click += (_, _) => radio.SetPicture(c.Id, p.Picture);
                menu.Items.Add(item);
            }
            picture.Flyout = menu;
            controls.Children.Add(picture);
            if (!view.Demo)
            {
                var forget = new Button { Content = new FontIcon { Glyph = "\uE711", FontSize = 12 }, Padding = new Thickness(8) };
                AutomationProperties.SetName(forget, $"{Radio.Said.Forget} {c.Name}");
                ToolTipService.SetToolTip(forget, $"{Radio.Said.Forget} {c.Name}");
                forget.Click += async (_, _) => await Forget(c);
                controls.Children.Add(forget);
            }
            body.Children.Add(SettingsKit.Row(c.Name, null, controls, SettingsKit.Glyph(c.Picture)));
        }

        // a computer has no camera to scan with: the link is the one way in
        var paste = new Button { Content = Radio.Wording.PasteLink, Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
        paste.Click += async (_, _) =>
        {
            var content = Clipboard.GetContent();
            var wrong = radio.Pair(content.Contains(StandardDataFormats.Text) ? await content.GetTextAsync() : "");
            // paired: Settings closes, onto the chat, as on the Mac; if not, it says why where he pasted
            if (wrong == null) Closing?.Invoke();
            else PairingPanel.Show(pairWrong, wrong);
        };
        var how = new TextBlock { TextWrapping = TextWrapping.Wrap, FontSize = 12, Foreground = SettingsKit.Quiet };
        how.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = Radio.Wording.HowToPairBefore });
        how.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = Radio.Wording.PairCommand, FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas") });
        how.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = Radio.Wording.HowToPairAfter + " " + Radio.Said.KeepLinkPrivate });
        var pairRow = SettingsKit.Row(Radio.Said.PairAnother, null, paste, "\uE710");
        ((Grid)pairRow.Child).Children.OfType<StackPanel>().First().Children.Add(how);
        body.Children.Add(pairRow);
        // or his phone adds this PC to every computer it is paired with, from a code shown here
        var showCode = new Button { Content = Radio.Joining.ShowCodeButton };
        AutomationProperties.SetName(showCode, Radio.Joining.ShowCodeButton);
        showCode.Click += (_, _) => radio.JoinShow(Role.Joiner);
        body.Children.Add(SettingsKit.Row(Radio.Joining.ShowCode, Radio.Joining.ShowCodeNote, showCode, ""));
        // and a new phone or computer is invited from here, to every computer this PC is paired with
        if (!view.Demo && computers.Length > 0)
        {
            var invite = new Button { Content = Radio.Joining.PairNewButton };
            AutomationProperties.SetName(invite, Radio.Joining.PairNewButton);
            invite.Click += (_, _) => radio.JoinShow(Role.Inviter);
            body.Children.Add(SettingsKit.Row(Radio.Joining.PairNew, Radio.Joining.PairNewNote, invite, ""));
        }
        pairWrong.HorizontalAlignment = HorizontalAlignment.Left;
        pairWrong.Margin = new Thickness(14, 0, 14, 4);
        body.Children.Add(pairWrong);

        if (view.Demo)
        {
            var leave = new Button { Content = Radio.Said.LeaveDemo };
            leave.Click += (_, _) => radio.LeaveDemo();
            body.Children.Add(SettingsKit.Row(Radio.Said.LeaveDemo, null, leave, "\uE89F"));
        }
        else if (computers.Length > 1)
        {
            var all = new Button { Content = Radio.Said.Forget };
            all.Click += async (_, _) => await ForgetAll();
            body.Children.Add(SettingsKit.Row(Radio.Said.ForgetAll, Radio.Said.ForgetAllNote, all, "\uE74D"));
        }
    }

    static FrameworkElement Labelled(DeskComputer c)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        row.Children.Add(new FontIcon { Glyph = SettingsKit.Glyph(c.Picture), FontSize = 14 });
        row.Children.Add(new TextBlock { Text = c.Name });
        AutomationProperties.SetName(row, c.Name);
        return row;
    }

    async Task Forget(DeskComputer c)
    {
        var dialog = new ContentDialog { XamlRoot = XamlRoot, Title = AirbandRadioMethods.ForgetQuestion(c.Name), Content = Radio.Said.ForgetNote, PrimaryButtonText = Radio.Said.Forget, CloseButtonText = Radio.Said.Cancel, DefaultButton = ContentDialogButton.Close };
        if (await SettingsKit.Ask(dialog) == ContentDialogResult.Primary) radio.Forget(c.Id);
    }

    async Task ForgetAll()
    {
        var dialog = new ContentDialog { XamlRoot = XamlRoot, Title = Radio.Said.ForgetAllQuestion, Content = Radio.Said.ForgetAllNote, PrimaryButtonText = Radio.Said.Forget, CloseButtonText = Radio.Said.Cancel, DefaultButton = ContentDialogButton.Close };
        if (await SettingsKit.Ask(dialog) == ContentDialogResult.Primary) radio.ForgetAll();
    }
}
