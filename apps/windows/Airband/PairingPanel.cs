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

    public PairingPanel(Radio radio)
    {
        this.radio = radio;
        var column = new StackPanel { Spacing = 18, MaxWidth = 440, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        column.Children.Add(new Image { Source = new Microsoft.UI.Xaml.Media.Imaging.BitmapImage(new Uri("ms-appx:///Assets/airband-256.png")), Width = 72, Height = 72 });
        column.Children.Add(new TextBlock { Text = "airband", FontSize = 28, FontWeight = FontWeights.SemiBold, HorizontalAlignment = HorizontalAlignment.Center });
        column.Children.Add(HowToPair(16));

        var paste = new Button { Content = Radio.Wording.PasteLink, Style = (Style)Application.Current.Resources["AccentButtonStyle"], HorizontalAlignment = HorizontalAlignment.Stretch, MinHeight = 40 };
        paste.Click += async (_, _) => await PasteAndPair();
        var demo = new HyperlinkButton { Content = Radio.Wording.TryDemo, HorizontalAlignment = HorizontalAlignment.Center };
        demo.Click += (_, _) => radio.TryDemo();
        ways.Children.Add(paste);
        ways.Children.Add(demo);
        column.Children.Add(ways);
        column.Children.Add(ring);
        column.Children.Add(connecting);
        Children.Add(column);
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
    /// say, and the window shows it.
    async Task PasteAndPair()
    {
        var content = Clipboard.GetContent();
        radio.Pair(content.Contains(StandardDataFormats.Text) ? await content.GetTextAsync() : "");
    }

    /// Pair another computer, from the list's foot: the same two ways in a dialog.
    public async void Ask(XamlRoot root)
    {
        var box = new PasswordBox { PlaceholderText = "airband://pair?…", PasswordRevealMode = PasswordRevealMode.Hidden };
        var content = new StackPanel { Spacing = 12 };
        content.Children.Add(HowToPair(14));
        content.Children.Add(box);
        var dialog = new ContentDialog { XamlRoot = root, Title = "Pair a computer", Content = content, PrimaryButtonText = "Pair", SecondaryButtonText = Radio.Wording.PasteLink, CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Primary };
        var answer = await dialog.ShowAsync();
        if (answer == ContentDialogResult.Primary && box.Password.Length > 0) radio.Pair(box.Password);
        else if (answer == ContentDialogResult.Secondary) await PasteAndPair();
    }
}
