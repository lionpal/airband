// The window's side of Settings and the first run: Settings in place of the chat, from the Settings item at the
// foot of the list or Ctrl+, (the Mac's Command-,); over the pairing screen before any computer is paired; the
// first run over everything the first time the app opens; and the question of which computer is the main one,
// once he has several and has not said.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.System;

namespace Airband;

public sealed partial class MainWindow
{
    SettingsPanel settings = null!;
    FirstRunPanel firstRun = null!;
    bool askingMain;
    /// Where Settings is now: the chat's place, or over the pairing screen.
    Panel? settingsHome;

    /// Settings is up in place of the chat (or of the pairing screen).
    bool SettingsOn => settings.Open;

    void SetUpSettings()
    {
        settings = new SettingsPanel(radio) { Visibility = Visibility.Collapsed };
        settings.Closing += CloseSettings;
        radio.AccountsAsked += OpenAccounts;
        firstRun = new FirstRunPanel(radio);
        FirstRunHost.Children.Add(firstRun);
        var comma = new KeyboardAccelerator { Key = (VirtualKey)0xBC, Modifiers = VirtualKeyModifiers.Control };
        comma.Invoked += (_, e) => { OpenSettings(); e.Handled = true; };
        Root.KeyboardAccelerators.Add(comma);
        // before any computer is paired there is no list with Settings at its foot: a gear in the corner opens it
        var gear = new Button { Content = new FontIcon { Glyph = "\uE713", FontSize = 16 }, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 8, 16, 0), Background = Palette.Clear, BorderThickness = new Thickness(0) };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(gear, Radio.Said.Settings);
        ToolTipService.SetToolTip(gear, Radio.Said.Settings + " (Ctrl+,)");
        gear.Click += (_, _) => OpenSettings();
        PairingHost.Children.Add(gear);
        // the Settings item at the foot of the list says its key, as a menu item does on the Mac
        Nav.Loaded += (_, _) => { if (Nav.SettingsItem is DependencyObject item) ToolTipService.SetToolTip(item, Radio.Said.Settings + " (Ctrl+,)"); };
        // the setting turned: every line follows it again, the ones he turned by hand too
        ShowWhole.Changed += () => { LineState.Whole.Clear(); radio.Refresh(); };
        radio.WatchNetwork();
        if (FirstRunPanel.Due) firstRun.Show();
        // development only: Settings open at launch, once the list is laid out (its Settings item is made with it), on the page AIRBAND_DEV_PAGE names, for a picture of it
        else if (Environment.GetEnvironmentVariable("AIRBAND_DEV_PAGE") is { Length: > 0 }) Nav.Loaded += (_, _) => OpenSettings();
    }

    void OpenSettings()
    {
        if (firstRun.Open) return;
        GridShown.On = false;
        settings.Show();
        Draw();
    }

    void CloseSettings()
    {
        if (!settings.Open) return;
        settings.Hide();
        Draw();
    }

    /// Settings, the first run and the main computer's question, as the view says: before the chat is drawn.
    void DrawSettings(DeskView view)
    {
        FirstRunHost.Visibility = firstRun.Open ? Visibility.Visible : Visibility.Collapsed;
        firstRun.Draw();
        // Settings lives in the chat's place once he is paired, and over the pairing screen before
        // (moved by hand: an element not laid out yet does not always say what holds it)
        var home = view.Paired ? Body : SettingsHost;
        if (settingsHome != home)
        {
            settingsHome?.Children.Remove(settings);
            home.Children.Add(settings);
            settingsHome = home;
        }
        settings.Visibility = SettingsOn ? Visibility.Visible : Visibility.Collapsed;
        SettingsHost.Visibility = SettingsOn && !view.Paired ? Visibility.Visible : Visibility.Collapsed;
        if (SettingsOn && !view.Paired) PairingHost.Visibility = Visibility.Collapsed;
        // the first run covers the whole window, as the phone's does: what is under it is out of reach of Tab and
        // of a screen reader too, not only hidden from sight
        if (firstRun.Open) Nav.Visibility = PairingHost.Visibility = Visibility.Collapsed;
        Header.Visibility = SettingsOn ? Visibility.Collapsed : Visibility.Visible;
        settings.Draw();
        if (view.ChooseMain && !firstRun.Open && !askingMain) AskMain();
    }

    /// Several computers and no main one chosen: he is asked once, before anything can be sent. Each is named as
    /// the core names it to him.
    async void AskMain()
    {
        // drawn before the window is laid out (paired with several at launch): a dialog has nowhere to show yet, and
        // showing it anyway ends the app. The next draw asks.
        if (Root.XamlRoot is null) return;
        askingMain = true;
        var list = new StackPanel { Spacing = 6 };
        var dialog = new ContentDialog { XamlRoot = Root.XamlRoot, Title = Radio.Said.MainComputer, Content = list };
        list.Children.Add(SettingsKit.Note(Radio.Said.MainComputerNote, 14));
        foreach (var c in radio.Computers)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
            row.Children.Add(new FontIcon { Glyph = SettingsKit.Glyph(c.Picture), FontSize = 16 });
            row.Children.Add(new TextBlock { Text = c.Name });
            var b = new Button { Content = row, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Left, MinHeight = 40 };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(b, c.Name);
            b.Click += (_, _) => { dialog.Hide(); radio.SetMainComputer(c.Id); };
            list.Children.Add(b);
        }
        try { await SettingsKit.Ask(dialog); }
        catch (Exception e) when (e is System.Runtime.InteropServices.COMException or InvalidOperationException) { }
        askingMain = false;
    }
}
