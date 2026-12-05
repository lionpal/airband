// Pairing, as on the Mac: a computer has no camera to scan the code with, so he pastes the link `airband pair`
// prints. The link is a secret: it is typed into a password box and never shown or logged.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.ApplicationModel.DataTransfer;

namespace Airband;

sealed partial class PairingPanel : Grid
{
    readonly Radio radio;
    readonly ProgressRing ring = new() { IsActive = true, Width = 28, Height = 28 };
    readonly TextBlock connecting = new() { Text = Radio.Wording.Connecting, HorizontalAlignment = HorizontalAlignment.Center, Opacity = 0.7 };
    readonly StackPanel ways = new() { Spacing = 14, HorizontalAlignment = HorizontalAlignment.Center };
    /// What went wrong, in the core's words, under the ways in: the problem bar is the chat's, not here yet.
    readonly TextBlock wrong = Told();

    public PairingPanel(Radio radio)
    {
        this.radio = radio;
        var column = new StackPanel { Spacing = 18, MaxWidth = 440, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        column.Children.Add(new Image { Source = new Microsoft.UI.Xaml.Media.Imaging.BitmapImage(new Uri("ms-appx:///Assets/airband-256.png")), Width = 72, Height = 72 });
        column.Children.Add(new TextBlock { Text = "airband", FontSize = 28, FontWeight = FontWeights.SemiBold, HorizontalAlignment = HorizontalAlignment.Center });
        column.Children.Add(HowToPair(16));

        var paste = new Button { Content = Radio.Wording.PasteLink, Style = (Style)Application.Current.Resources["AccentButtonStyle"], HorizontalAlignment = HorizontalAlignment.Stretch, MinHeight = 40 };
        paste.Click += async (_, _) => await PasteAndPair();
        // Ctrl+V does it too (MainWindow.TitleBar.cs), as Command-V does on the Mac
        ToolTipService.SetToolTip(paste, Radio.Wording.PasteLink + " (Ctrl+V)");
        var demo = new HyperlinkButton { Content = Radio.Wording.TryDemo, HorizontalAlignment = HorizontalAlignment.Center };
        demo.Click += (_, _) => radio.TryDemo();
        ways.Children.Add(paste);
        ways.Children.Add(demo);
        column.Children.Add(ways);
        column.Children.Add(wrong);
        column.Children.Add(ring);
        column.Children.Add(connecting);
        Children.Add(column);
        // whatever he must be told before he has paired (a link that is wrong, a download that failed) is shown
        // here, and goes by itself after a few seconds, as on the Mac
        radio.Problem += text => Show(wrong, text);
    }

    /// Red words for what went wrong, read out by a screen reader as they come.
    internal static TextBlock Told() => new()
    {
        FontSize = 13,
        Foreground = SettingsKit.Red,
        TextWrapping = TextWrapping.Wrap,
        TextAlignment = TextAlignment.Center,
        HorizontalAlignment = HorizontalAlignment.Center,
        Visibility = Visibility.Collapsed,
    };

    /// Show what went wrong, for a few seconds.
    internal static void Show(TextBlock told, string? text)
    {
        told.Text = text ?? "";
        told.Visibility = string.IsNullOrEmpty(text) ? Visibility.Collapsed : Visibility.Visible;
        if (string.IsNullOrEmpty(text)) return;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetLiveSetting(told, Microsoft.UI.Xaml.Automation.Peers.AutomationLiveSetting.Assertive);
        if (Microsoft.UI.Xaml.Automation.Peers.FrameworkElementAutomationPeer.FromElement(told) is { } peer)
            peer.RaiseAutomationEvent(Microsoft.UI.Xaml.Automation.Peers.AutomationEvents.LiveRegionChanged);
        var timer = told.DispatcherQueue.CreateTimer();
        timer.Interval = TimeSpan.FromSeconds(6);
        timer.IsRepeating = false;
        timer.Tick += (_, _) => { if (told.Text == text) Show(told, null); };
        timer.Start();
    }

    public void Draw(DeskView view)
    {
        // paired and still being reached for the first time: loading, not a way in
        var waiting = view.Connecting;
        ways.Visibility = waiting ? Visibility.Collapsed : Visibility.Visible;
        ring.Visibility = connecting.Visibility = waiting ? Visibility.Visible : Visibility.Collapsed;
    }

    /// How to pair: run the command there, copy the link it prints, then paste it here. The core's words.
    static RichTextBlock HowToPair(double size)
    {
        var words = new Paragraph();
        words.Inlines.Add(new Run { Text = Radio.Wording.HowToPairBefore });
        words.Inlines.Add(new Run { Text = Radio.Wording.PairCommand, FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas"), FontWeight = FontWeights.Medium });
        words.Inlines.Add(new Run { Text = Radio.Wording.HowToPairAfter });
        var block = new RichTextBlock { FontSize = size, TextAlignment = TextAlignment.Center, TextWrapping = TextWrapping.Wrap, Opacity = 0.85 };
        block.Blocks.Add(words);
        return block;
    }

    /// Pair with what is on the clipboard. What is wrong with it (nothing there, not a link) is the core's to
    /// say, and the window shows it. What was wrong, or nothing when it was taken.
    public async Task<string?> PasteAndPair() => radio.Pair(await Pasted());

    /// The text on the clipboard, or nothing.
    static async Task<string> Pasted()
    {
        try
        {
            var content = Clipboard.GetContent();
            return content.Contains(StandardDataFormats.Text) ? await content.GetTextAsync() : "";
        }
        // another program holds the clipboard: as if nothing were on it, which the core says
        catch (System.Runtime.InteropServices.COMException) { return ""; }
    }

    /// Pair another computer, from the list's foot: the same two ways in a dialog. It stays open on a link that
    /// is wrong, saying what is, as the Mac's sheet does; Ctrl+V pastes and pairs, as Command-V does there.
    public async void Ask(XamlRoot root)
    {
        var box = new PasswordBox { PlaceholderText = "airband://pair?…", PasswordRevealMode = PasswordRevealMode.Hidden };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(box, "Pairing link");
        var told = Told();
        told.TextAlignment = TextAlignment.Left;
        told.HorizontalAlignment = HorizontalAlignment.Left;
        var content = new StackPanel { Spacing = 12 };
        content.Children.Add(HowToPair(14));
        content.Children.Add(box);
        content.Children.Add(told);
        var dialog = new ContentDialog { XamlRoot = root, Title = "Pair a computer", Content = content, PrimaryButtonText = "Pair", SecondaryButtonText = Radio.Wording.PasteLink, CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Primary };
        dialog.PrimaryButtonClick += (_, e) =>
        {
            if (radio.Pair(box.Password) is { } wrong) { e.Cancel = true; Show(told, wrong); }
        };
        dialog.SecondaryButtonClick += async (_, e) =>
        {
            var wait = e.GetDeferral();
            if (await PasteAndPair() is { } wrong) { e.Cancel = true; Show(told, wrong); }
            wait.Complete();
        };
        // in the box Ctrl+V pastes into the box, as it does in any box; anywhere else in the dialog it pairs
        var paste = new Microsoft.UI.Xaml.Input.KeyboardAccelerator { Key = Windows.System.VirtualKey.V, Modifiers = Windows.System.VirtualKeyModifiers.Control };
        paste.Invoked += async (_, e) =>
        {
            e.Handled = true;
            if (await PasteAndPair() is { } wrong) Show(told, wrong); else dialog.Hide();
        };
        content.KeyboardAccelerators.Add(paste);
        await dialog.ShowAsync();
    }
}
